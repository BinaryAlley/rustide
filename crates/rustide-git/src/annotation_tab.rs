//! The [`AnnotationTab`] type: a file with who changed each of its lines last, in a tab of its own (GITLINK-040, GITLINK-041, GITLINK-043).

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyView, App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Task, WeakEntity, Window, div,
};
use rustide_commands::{CommandArguments, CommandOrigin, Guarded, ReadingNeeds};
use rustide_editor_view::{EditorView, MarginNote, MarginNoteActions, TextWithNotes};
use rustide_platform::is_same_path;
use rustide_text::TextSnapshot;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, DocumentView, DocumentVisibility, FileAccess, SEARCH_CLOSED_TO_AGENTS, TextPart, TextSurfaceHandle,
    TooltipView, drop_in_background, local_time_text, menu_rows_state, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    AnnotationRequest, GitService, RepositoryPath, StoredText,
    annotation_block::{AnnotatedRepository, BlockDetails, CommittedBlock, DetailsReading, ShownBlock, is_told},
    annotation_reading::{AnnotationReading, ReadTexts, ShownText, ToldNotes, tell_notes},
    annotations::{Annotations, ArrivingAnnotations, LineNote},
    changes_model::{shown_in_lines, shown_on_one_line},
    changes_window::short_id,
    commit_files_state::told_reason,
    compared_commits_access::{Asker, FollowedFiles, FollowedPlaces},
    history_commands::OPEN_COMMIT_DETAILS_IN_TAB,
};

/// From how many lines on Git is asked about those in view first. In a shorter file that would only cost time.
const LONG_FILE: usize = 1_000;

/// What an agent is told in place of why there are no notes.
const NO_NOTES: &str = "Git could not tell who changed these lines.";

/// A file with who changed each of its lines last (GITLINK-040).
pub(crate) struct AnnotationTab {
    /// What the document well keeps the tab as.
    identifier: PathBuf,
    /// The Git feature, which knows which repository is shown.
    service: WeakEntity<GitService>,
    /// The repository that the file is in, as it was found with the last reading (GITBASE-104).
    repository: AnnotatedRepository,
    /// Whether it shows the text of its commit, which stays, and not the file as it is now (GITLINK-043).
    is_version: bool,
    /// The file.
    file: PathBuf,
    /// Its path in the repository.
    place: RepositoryPath,
    /// The commit that the notes are from.
    commit: String,
    /// The commit that they are read for, which is another one while that is under way.
    pub(crate) wanted_commit: String,
    /// What was read of the blocks whose tooltip was wanted, by their first lines.
    details: HashMap<usize, BlockDetails>,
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
    /// Creates the tab of `service` for what `reading` has read of the file at `place` in the repository, and begins to ask Git.
    pub(crate) fn new(
        service: WeakEntity<GitService>,
        identifier: PathBuf,
        place: RepositoryPath,
        reading: &AnnotationReading,
        texts: ReadTexts,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let ReadTexts { commit, shown, stored, arriving, destination } = texts;
        let text = TextWithNotes { path: reading.file.clone(), text: shown, destination: Some(destination) };
        let actions = Self::note_actions(&context.weak_entity());
        let editor = text.create(context);
        editor.update(context, |view, _| view.set_margin_note_actions(actions));
        let mut tab = Self {
            identifier,
            service,
            repository: reading.repository(),
            is_version: matches!(reading.shown, ShownText::Stored),
            file: reading.file.clone(),
            place,
            commit: commit.clone(),
            wanted_commit: commit,
            details: HashMap::new(),
            editor,
            annotations: Arc::default(),
            notes: Arc::from([]),
            problem: None,
            telling: None,
            state_number: 0,
            followed: FollowedFiles::default(),
        };
        tab.ask(stored, arriving, context);
        tab
    }

    /// Returns what the document well keeps the tab of `file` as, or of an earlier version of it, which has a `number`. Agents can read it, so it does not name
    /// the commit, which the title keeps from them.
    pub(crate) fn identifier_of(file: &Path, number: Option<usize>) -> PathBuf {
        PathBuf::from(
            number.map_or_else(|| format!("annotations:{}", file.display()), |counted| format!("annotations-of-version:{counted}:{}", file.display())),
        )
    }

    /// Returns whether it shows `file` as `version` has it, a commit of the repository at a folder, or as it is now for `None`. The file as it is now has one
    /// tab, whichever repository it is in.
    pub(crate) fn is_of(&self, file: &Path, version: Option<(&Path, &str)>) -> bool {
        let is_version = |(top_folder, commit): (&Path, &str)| self.commit == commit && is_same_path(self.top_folder(), top_folder);
        self.file == file && self.is_version == version.is_some() && version.is_none_or(is_version)
    }

    /// Returns the top folder of the repository that the tab belongs to.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.repository.top_folder
    }

    /// Returns whether it is the version of `commit`, or a line has a note of that. Only its whole id counts.
    pub(crate) fn names_commit(&self, commit: &str) -> bool {
        self.commit == commit || self.annotations.blocks().iter().any(|block| block.commit.as_ref().is_some_and(|known| known.id == commit))
    }

    /// Returns whether its notes are to be those of `commit`, which is checked out now, and are of another one.
    pub(crate) fn is_outdated(&self, commit: &str) -> bool {
        !self.is_version && self.wanted_commit != commit
    }

    /// Returns the file.
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Returns the text that is shown.
    pub(crate) fn text(&self, app: &App) -> Option<TextSnapshot> {
        self.editor.read(app).text_snapshot()
    }

    /// Shows what `reading` has read of the file at `place` in the repository that it is in now, in place of what is there. The notes of before stay until
    /// others come when the text is the same.
    pub(crate) fn take(&mut self, place: RepositoryPath, reading: &AnnotationReading, texts: ReadTexts, context: &mut Context<'_, Self>) {
        self.repository = reading.repository();
        self.place = place;
        self.followed = FollowedFiles::default();
        self.commit.clone_from(&reading.commit);
        self.wanted_commit.clone_from(&reading.commit);
        let ReadTexts { shown, stored, arriving, destination, .. } = texts;
        self.editor.update(context, |editor, _| editor.set_noted_destination(destination));
        if !self.text(context).is_some_and(|known| known.has_text(&shown.text)) {
            self.show_notes(Arc::default(), Arc::from([]), context);
            self.editor.update(context, |editor, editor_context| editor.take_text_with_notes(shown, editor_context));
        }
        self.ask(stored, arriving, context);
    }

    /// Says that there are no notes for the commit that is checked out now, for `reason`, and shows those of before no longer (GITLINK-041).
    pub(crate) fn fail(&mut self, reason: String, context: &mut Context<'_, Self>) {
        self.telling = None;
        self.commit.clone_from(&self.wanted_commit);
        self.problem = Some(reason.into());
        self.show_notes(Arc::default(), Arc::from([]), context);
    }

    /// Asks Git about the lines, those in view first when there are many (GITLINK-044).
    fn ask(&mut self, stored: StoredText, arriving: ArrivingAnnotations, context: &mut Context<'_, Self>) {
        self.problem = None;
        let line_count = stored.line_count();
        let first_lines = if line_count > LONG_FILE { arriving.first_lines(&self.editor.read(context).shown_lines()) } else { None };
        let request = AnnotationRequest { commit: self.commit.clone(), path: stored.path, line_count, first_lines };
        let running = self.repository.reader.start_annotation_read(&self.repository.top_folder, request);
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
        // A block can have grown.
        self.details.clear();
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
        let title = commit.map_or_else(|| format!("{name} (Annotated)"), |id| format!("{name} ({}) (Annotated)", short_id(id)));
        shown_on_one_line(&title).into()
    }

    /// Returns what the notes do for the pointer in `tab` (GITLINK-043).
    fn note_actions(tab: &WeakEntity<Self>) -> MarginNoteActions {
        let [linked, told, offered] = [tab.clone(), tab.clone(), tab.clone()];
        MarginNoteActions {
            open_link: Rc::new(move |line, app| {
                if let Ok(Some(block)) = linked.read_with(app, |this, _| this.committed_block(line)) {
                    let arguments = CommandArguments::default().with("commit", block.told.commit.id.clone()).with("path", block.told.path.to_text());
                    let outcome = CommandDispatcher::run(OPEN_COMMIT_DETAILS_IN_TAB, &arguments, app);
                    tracing::debug!(?outcome, "the id beside a line was clicked");
                }
            }),
            tooltip: Rc::new(move |line, app| Self::show_tooltip(&told, line, app)),
            menu: Rc::new(move |line, app| {
                offered.read_with(app, |this, tab_app| this.with_block(line, tab_app, |asker, block| block.menu(asker))).ok().flatten().unwrap_or_default()
            }),
        }
    }

    /// Returns the tooltip of the block at `line` in `tab`. What Git still has to be asked for comes into it when it is there.
    fn show_tooltip(tab: &WeakEntity<Self>, line: usize, app: &mut App) -> AnyView {
        let text_now = move |known: &WeakEntity<Self>, text_app: &App| {
            let told = known.read_with(text_app, |this, tab_app| this.with_block(line, tab_app, |asker, block| shown_in_lines(&block.tooltip(asker))));
            told.ok().flatten().unwrap_or_default()
        };
        let text = text_now(tab, app);
        let view = app.new(|_| TooltipView::wrapped(&text));
        if let Ok(Some(reading)) = tab.update(app, |this, context| this.read_details(line, context)) {
            let (known, shown) = (tab.clone(), view.downgrade());
            app.spawn(async move |task_app: &mut AsyncApp| {
                reading.await;
                let whole = task_app.update(|text_app| text_now(&known, text_app));
                if whole.is_empty() {
                    // The notes went meanwhile, so what is said stays until the pointer moves.
                    return;
                }
                if let Err(error) = shown.update(task_app, |tooltip, context| tooltip.set_text(&whole, context)) {
                    tracing::trace!(%error, "a tooltip was gone before everything was read for it");
                }
            })
            .detach();
        }
        view.into()
    }

    /// Returns what `work` makes of the block at `line`, from 0, and of who asks, or `None` where there is no block.
    fn with_block<T>(&self, line: usize, app: &App, work: impl FnOnce(Asker<'_>, &ShownBlock<'_>) -> T) -> Option<T> {
        let block = self.annotations.block_at(line)?;
        let shown = ShownBlock {
            lines: block.lines.clone(),
            committed: self.committed_block(line),
            details: self.details.get(&block.lines.start),
            top_folder: &self.repository.top_folder,
            place: &self.place,
            is_repository_shown: self.service.upgrade().is_some_and(|git| git.read(app).shows_repository(self.top_folder())),
        };
        let access = FileAccess::now(app);
        let asker = Asker { access: &access, places: self.followed.known_to(CommandDispatcher::origin(app)).map(AsRef::as_ref) };
        Some(work(asker, &shown))
    }

    /// Returns what Git said of the block at `line`, or `None` when it is not committed or there is none.
    fn committed_block(&self, line: usize) -> Option<CommittedBlock> {
        let lines = &self.annotations.block_at(line)?.lines;
        let LineNote::Committed { told, original_line: first } = self.annotations.note(lines.start)? else { return None };
        let LineNote::Committed { original_line: last, .. } = self.annotations.note(lines.end.checked_sub(1)?)? else { return None };
        Some(CommittedBlock { told, original_lines: first..last.saturating_add(1) })
    }

    /// Reads in the background what the tooltip of the block at `line` says and is not known yet, for whoever this happens for. Returns `None` when there is
    /// nothing to read.
    fn read_details(&self, line: usize, context: &Context<'_, Self>) -> Option<Task<()>> {
        let access = FileAccess::now(context);
        let first_line = self.annotations.block_at(line)?.lines.start;
        if self.details.get(&first_line).is_some_and(|known| known.is_whole || !access.is_unrestricted()) {
            return None;
        }
        let reading = DetailsReading { repository: self.repository.clone(), block: self.committed_block(line)?, access };
        let annotations = Arc::downgrade(&self.annotations);
        let details = context.background_spawn(async move { reading.read() });
        Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let read = details.await;
            let kept = tab.update(task_context, |this, tab_context| match read {
                // Other notes can have come meanwhile.
                Ok(found) if annotations.ptr_eq(&Arc::downgrade(&this.annotations)) => {
                    this.details.insert(first_line, found);
                    this.tell(tab_context);
                }
                Ok(_) => {}
                Err(reason) => tracing::debug!(reason, "the commit of a note could not be read"),
            });
            tracing::trace!(is_there = kept.is_ok(), "the commit of a note was read");
        }))
    }

    /// Returns the line of the caret, from 0.
    fn caret_line(&self, app: &App) -> Option<usize> {
        self.editor.read(app).model().map(|model| model.caret_line().get())
    }

    /// Finds out in the background what a tooltip says of the block with the caret, and where the paths that the notes name lead now, for the reading of an
    /// agent that follows. Until then nothing is told to it. Dropping the task gives the look up.
    pub(crate) fn look_for_reading(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        let details = self.caret_line(context).and_then(|line| self.read_details(line, context));
        if access.is_unrestricted() {
            return details.unwrap_or_else(|| Task::ready(()));
        }
        let asker = CommandDispatcher::origin(context);
        self.followed.begin(asker, |known| AgentConnections::has_ended(context, known));
        let (top_folder, place, annotations) = (self.repository.top_folder.clone(), self.place.clone(), Arc::clone(&self.annotations));
        let finding = context.background_spawn(async move {
            let paths = annotations.paths();
            Arc::new(FollowedPlaces::of_paths(&top_folder, paths.into_iter().chain([&place]), &access))
        });
        context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            if let Some(reading) = details {
                reading.await;
            }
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
        let mut items = (first..count).filter_map(|line| line_to_json(line, &self.annotations, &self.repository.top_folder, asker));
        json!({
            "path": self.file.display().to_string(),
            "commit": self.commit,
            "isReading": self.telling.is_some() || self.wanted_commit != self.commit,
            "problem": told_reason(self.problem.as_deref(), NO_NOTES, app),
            "caretNote": self.caret_note(app),
            "stateNumber": self.state_number,
            "lineCount": count,
            "firstLine": first,
            "lines": read_items(&mut items),
        })
    }

    /// Returns what the state tells of the block with the caret, or null without one.
    fn caret_note(&self, app: &App) -> Value {
        let told = self.caret_line(app).and_then(|line| {
            self.with_block(line, app, |asker, block| {
                json!({
                    "firstLine": block.lines.start.saturating_add(1),
                    "lastLine": block.lines.end,
                    "tooltip": block.tooltip(asker),
                    "contextMenu": menu_rows_state(&block.menu(asker), app),
                })
            })
        });
        told.unwrap_or_default()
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
        format!("{}\n{}", shown_on_one_line(&self.file.display().to_string()), self.commit).into()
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

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        // As in a comparison, searching stays closed to agents here.
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Err(SEARCH_CLOSED_TO_AGENTS.to_owned());
        }
        Ok(vec![TextPart { name: "text", surface: TextSurfaceHandle::new(&self.editor), changes: None, joined: None }])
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
            let is_open = is_told(&told.path, top_folder, asker);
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
