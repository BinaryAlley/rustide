//! The [`AnnotationTab`] type: a file with who changed each of its lines last, in a tab of its own (GITLINK-040, GITLINK-041).

use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{
    AnyView, App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Task, WeakEntity, Window, div,
};
use rustide_commands::{CommandOrigin, Guarded, ReadingNeeds};
use rustide_editor_view::{EditorView, MarginNote, TextWithNotes};
use rustide_text::TextSnapshot;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, DocumentView, DocumentVisibility, FileAccess, TextPart, TextSurfaceHandle, drop_in_background,
    local_time_text, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    AnnotationRequest, RepositoryPath, RepositoryReader, StoredText,
    annotation_reading::{AnnotationReading, ReadTexts, ToldNotes, tell_notes},
    annotations::{Annotations, ArrivingAnnotations, LineNote},
    changes_rows::absolute_os_path,
    changes_window::short_id,
    compared_commits_access::{Asker, FollowedFiles, FollowedPlaces},
};

/// From how many lines on Git is asked about those in view first. In a shorter file that would only cost time.
const LONG_FILE: usize = 1_000;

/// A file with who changed each of its lines last (GITLINK-040).
pub(crate) struct AnnotationTab {
    /// What the document well keeps the tab as.
    identifier: PathBuf,
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The file.
    file: PathBuf,
    /// Its path in the repository.
    place: RepositoryPath,
    /// The commit that the notes are from.
    commit: String,
    /// The commit that they are read for, which is another one while that is under way.
    pub(crate) wanted_commit: String,
    /// The editor with the text.
    editor: Entity<EditorView>,
    /// What is known of the lines.
    annotations: Arc<Annotations>,
    /// The same as the editor shows it.
    notes: Arc<[MarginNote]>,
    /// Why some lines have no notes, or why there are none for the commit that is checked out now.
    problem: Option<SharedString>,
    /// Takes in what Git tells. Dropping it ends Git.
    telling: Option<Task<()>>,
    /// Grows with everything that the state tells.
    state_number: u64,
    /// Where the paths lead that the notes name, for agents.
    followed: FollowedFiles,
}

impl AnnotationTab {
    /// Creates the tab for what `reading` has read of the file at `place` in the repository, and begins to ask Git.
    pub(crate) fn new(identifier: PathBuf, place: RepositoryPath, reading: &AnnotationReading, texts: ReadTexts, context: &mut Context<'_, Self>) -> Self {
        let ReadTexts { shown, stored, arriving, destination } = texts;
        let text = TextWithNotes { path: reading.file.clone(), text: shown, destination: Some(destination) };
        let mut tab = Self {
            identifier,
            top_folder: reading.top_folder.clone(),
            file: reading.file.clone(),
            place,
            commit: reading.commit.clone(),
            wanted_commit: reading.commit.clone(),
            editor: text.create(context),
            annotations: Arc::default(),
            notes: Arc::from([]),
            problem: None,
            telling: None,
            state_number: 0,
            followed: FollowedFiles::default(),
        };
        tab.ask(&reading.reader, stored, arriving, context);
        tab
    }

    /// Returns what the document well keeps the tab of `file` as.
    pub(crate) fn identifier_of(file: &Path) -> PathBuf {
        PathBuf::from(format!("annotations:{}", file.display()))
    }

    /// Returns the file.
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Returns the text that is shown.
    pub(crate) fn text(&self, app: &App) -> Option<TextSnapshot> {
        self.editor.read(app).text_snapshot()
    }

    /// Shows what `reading` has read, in place of what is there. The notes of before stay until others come when the text is the same.
    pub(crate) fn take(&mut self, reading: &AnnotationReading, texts: ReadTexts, context: &mut Context<'_, Self>) {
        self.commit.clone_from(&reading.commit);
        self.wanted_commit.clone_from(&reading.commit);
        let ReadTexts { shown, stored, arriving, .. } = texts;
        if !self.text(context).is_some_and(|known| known.has_text(&shown.text)) {
            self.show_notes(Arc::default(), Arc::from([]), context);
            self.editor.update(context, |editor, editor_context| editor.take_text_with_notes(shown, editor_context));
        }
        self.ask(&reading.reader, stored, arriving, context);
    }

    /// Says that there are no notes for the commit that is checked out now, for `reason`, and shows those of before no longer (GITLINK-041).
    pub(crate) fn fail(&mut self, reason: String, context: &mut Context<'_, Self>) {
        self.telling = None;
        self.commit.clone_from(&self.wanted_commit);
        self.problem = Some(reason.into());
        self.show_notes(Arc::default(), Arc::from([]), context);
    }

    /// Asks Git about the lines, those in view first when there are many (GITLINK-044).
    fn ask(&mut self, reader: &Arc<dyn RepositoryReader>, stored: StoredText, arriving: ArrivingAnnotations, context: &mut Context<'_, Self>) {
        self.problem = None;
        let line_count = stored.line_count();
        let first_lines = if line_count > LONG_FILE { arriving.first_lines(&self.editor.read(context).shown_lines()) } else { None };
        let request = AnnotationRequest { commit: self.commit.clone(), path: stored.path, line_count, first_lines };
        let running = reader.start_annotation_read(&self.top_folder, request);
        // One at a time, so that a user interface that is busy gets fewer and larger parts.
        let (sender, told) = async_channel::bounded(1);
        let finding = context.background_spawn(tell_notes(arriving, running, context.background_executor().clone(), sender));
        self.telling = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let _finding = finding;
            while let Ok(part) = told.recv().await {
                if tab.update(task_context, |this, update_context| this.show_part(part, update_context)).is_err() {
                    return;
                }
            }
        }));
        self.tell(context);
    }

    /// Shows the notes that are there by now.
    fn show_part(&mut self, part: ToldNotes, context: &mut Context<'_, Self>) {
        if let Some(ending) = part.ending {
            self.problem = ending.err().map(SharedString::from);
            self.telling = None;
        }
        self.show_notes(part.annotations, part.notes, context);
    }

    /// Shows `notes`, which say what `annotations` knows. Those of before are many in a long file, so they are freed in the background.
    fn show_notes(&mut self, annotations: Arc<Annotations>, notes: Arc<[MarginNote]>, context: &mut Context<'_, Self>) {
        let before = (mem::replace(&mut self.annotations, annotations), mem::replace(&mut self.notes, Arc::clone(&notes)));
        self.editor.update(context, |editor, editor_context| editor.set_margin_notes(notes, editor_context));
        drop_in_background(before, context);
        self.tell(context);
    }

    /// Tells whoever shows the tab that something about it is new.
    fn tell(&mut self, context: &mut Context<'_, Self>) {
        self.state_number = self.state_number.wrapping_add(1);
        context.notify();
    }

    /// Returns the title, with the commit unless `commit` is `None`.
    fn title_with(&self, commit: Option<&str>) -> SharedString {
        let name = self.file.file_name().map_or_else(|| self.file.display().to_string(), |name| name.to_string_lossy().into_owned());
        commit.map_or_else(|| format!("{name} (Annotated)"), |id| format!("{name} ({}) (Annotated)", short_id(id))).into()
    }

    /// Finds out in the background where the paths that the notes name lead now, for the reading of an agent that follows. Until then nothing is told to it.
    /// Dropping the task gives the look up.
    pub(crate) fn look_for_reading(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        if access.is_unrestricted() {
            return Task::ready(());
        }
        let asker = CommandDispatcher::origin(context);
        self.followed.begin(asker, |known| AgentConnections::has_ended(context, known));
        let (top_folder, place, annotations) = (self.top_folder.clone(), self.place.clone(), Arc::clone(&self.annotations));
        let finding = context.background_spawn(async move {
            let paths = annotations.paths();
            Arc::new(FollowedPlaces::of_paths(&top_folder, paths.into_iter().chain([&place]), &access))
        });
        context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let places = finding.await;
            let kept = tab.update(task_context, |this, _| this.followed.keep(asker, places));
            tracing::trace!(is_there = kept.is_ok(), "the paths that the notes beside lines name were followed");
        })
    }

    /// Returns what the state tells of the tab from line `first` on to whoever reads it, with the lines that `read_items` takes.
    pub(crate) fn to_json(&self, first: usize, read_items: impl FnOnce(&mut dyn Iterator<Item = Value>) -> Vec<Value>, app: &App) -> Value {
        let access = FileAccess::now(app);
        let asker = Asker { access: &access, places: self.followed.known_to(CommandDispatcher::origin(app)).map(AsRef::as_ref) };
        if asker.check_told(&self.file).is_err() {
            return json!({ "withheld": true });
        }
        let count = self.annotations.noted_line_count();
        let mut items = (first..count).filter_map(|line| line_to_json(line, &self.annotations, &self.top_folder, asker));
        json!({
            "path": self.file.display().to_string(),
            "commit": self.commit,
            "isReading": self.telling.is_some() || self.wanted_commit != self.commit,
            "problem": self.problem.as_ref().map(ToString::to_string),
            "stateNumber": self.state_number,
            "lineCount": count,
            "firstLine": first,
            "lines": read_items(&mut items),
        })
    }
}

impl Focusable for AnnotationTab {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.editor.focus_handle(app)
    }
}

impl DocumentView for AnnotationTab {
    fn title(&self) -> SharedString {
        self.title_with(None)
    }

    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        Some(Guarded::new(self.title_with(Some(&self.commit)), ReadingNeeds::of_closed_file()))
    }

    fn tooltip(&self) -> SharedString {
        self.file.display().to_string().into()
    }

    fn path(&self) -> &Path {
        &self.identifier
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        "annotate"
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> Value {
        json!({ "kind": "annotations", "isReading": self.telling.is_some() })
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        Some(self.editor.clone().into())
    }

    fn text_parts(&self, app: &App) -> Vec<TextPart> {
        // As in a comparison, searching stays closed to agents here.
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Vec::new();
        }
        vec![TextPart { name: "text", surface: TextSurfaceHandle::new(&self.editor), changes: None, joined: None }]
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.editor.update(context, |editor, editor_context| editor.set_visibility(visibility, editor_context));
    }
}

impl Render for AnnotationTab {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let problem = self.problem.clone().map(|told| {
            div()
                .debug_selector(|| "annotations-problem".to_owned())
                .flex_none()
                .p(to_pixels(theme.metrics.git_history_gap_medium))
                .bg(to_color(theme.colors.tool_window_background))
                .text_color(to_color(theme.colors.text_primary))
                .child(told)
        });
        div()
            .debug_selector(|| "annotations".to_owned())
            .size_full()
            .flex()
            .flex_col()
            .children(problem)
            .child(div().flex_1().min_h_0().child(self.editor.clone()))
    }
}

/// Returns what the state tells of `line`, from 0, to `asker`, who gets a path only when it is open to them (GITLINK-045).
fn line_to_json(line: usize, annotations: &Annotations, top_folder: &Path, asker: Asker<'_>) -> Option<Value> {
    let number = line.saturating_add(1);
    match annotations.note(line)? {
        LineNote::End => None,
        LineNote::Awaited => Some(json!({ "line": number, "isCommitted": null })),
        LineNote::NotCommitted => Some(json!({ "line": number, "isCommitted": false })),
        LineNote::Committed { told, original_line } => {
            let path = absolute_os_path(top_folder, &told.path);
            let is_open = path.is_some_and(|named| asker.check_told(&named).is_ok()) || asker.access.is_unrestricted();
            Some(json!({
                "line": number,
                "isCommitted": true,
                "commit": told.commit.id,
                "author": told.commit.author.name,
                "email": told.commit.author.email,
                "date": told.commit.author_date.and_then(local_time_text),
                "message": told.commit.summary,
                "isHistoryCutOff": told.commit.is_history_cut_off,
                "path": is_open.then(|| told.path.to_text()),
                "isPathWithheld": !is_open,
                "originalLine": original_line.saturating_add(1),
            }))
        }
    }
}
