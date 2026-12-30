//! [`FakeDocumentView`]: a document editor's view that tests control.

use std::path::{Path, PathBuf};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Styled as _, Task, Window, div};
use rustide_commands::Guarded;
use rustide_text::{ByteOffset, LineIndex, TextChange, TextPosition, TextSnapshot, TextVersion};
use rustide_user_interface::{DocumentSave, DocumentSaveAs, DocumentView, NavigationService, READ_PROGRAM_OUTPUT, SaveTarget, WritingStart, file_icon};
use rustide_workspace::{FileFingerprint, FileKind};
use serde_json::{Value, json};

/// A document view whose dirty flag, save outcome, caret and lines a test sets, and which counts its saves.
pub(crate) struct FakeDocumentView {
    /// The document's file, or the identifier of a document that is not a file.
    pub(crate) path: PathBuf,
    /// Whether the document shows a file (DOCWELL-040).
    pub(crate) is_file: bool,
    /// The file of the project that it is about, when it shows no file.
    pub(crate) colored_project: Option<PathBuf>,
    /// The icon of its own that it names; without it, the icon is that of its kind of file.
    pub(crate) own_icon: Option<&'static str>,
    /// Whether it has unsaved changes.
    pub(crate) is_dirty: bool,
    /// Whether a change is drawn in it that is not made.
    pub(crate) has_preview: bool,
    /// What would be lost with it when it closes.
    pub(crate) loss_on_closing: Option<&'static str>,
    /// The name on its tab that an agent reads only with Read Program Output; without it the name is that of the path.
    pub(crate) guarded_title: Option<&'static str>,
    /// What saving returns.
    pub(crate) save_outcome: Result<(), String>,
    /// How many times it was saved.
    pub(crate) saves: usize,
    /// The mark of what another program has written into its file, over which it is only saved when that was decided, or `None` when nobody has.
    pub(crate) disk_mark: Option<FileFingerprint>,
    /// What its next save waits for before it ends, or `None` when it ends at once. What was there when the save began is what is written.
    pub(crate) save_gate: Option<oneshot::Receiver<()>>,
    /// What it waits for before each save, with why it is not saved then, or `None` when there is nothing to do before.
    pub(crate) preparation: Option<(oneshot::Receiver<()>, Result<(), String>)>,
    /// Its focus handle.
    pub(crate) focus_handle: FocusHandle,
    /// Where its caret is; going to a place in the document moves it there.
    pub(crate) caret: TextPosition,
    /// The text of its lines, from the first.
    pub(crate) lines: Vec<String>,
    /// The text that it has as a whole, which it can only be saved under another name with; `None` when it has none.
    pub(crate) text: Option<TextSnapshot>,
}

impl FakeDocumentView {
    /// Creates a clean document view of `path` that saves successfully.
    pub(crate) fn new(path: &Path, context: &mut Context<'_, Self>) -> Self {
        Self {
            path: path.to_path_buf(),
            is_file: true,
            colored_project: None,
            own_icon: None,
            is_dirty: false,
            has_preview: false,
            loss_on_closing: None,
            guarded_title: None,
            save_outcome: Ok(()),
            saves: 0,
            disk_mark: None,
            save_gate: None,
            preparation: None,
            focus_handle: context.focus_handle(),
            caret: TextPosition::new(LineIndex::new(0), ByteOffset::new(0)),
            lines: Vec::new(),
            text: None,
        }
    }
}

impl Focusable for FakeDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| "fake-document".to_owned())
    }
}

impl DocumentView for FakeDocumentView {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        self.guarded_title.map(|title| Guarded::new(title.into(), Some(&READ_PROGRAM_OUTPUT)))
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        self.is_file
    }

    fn colored_project(&self) -> Option<&Path> {
        self.colored_project.as_deref()
    }

    fn icon_name(&self) -> &'static str {
        self.own_icon.unwrap_or_else(|| file_icon(FileKind::of_path(&self.path)))
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn shows_modified_marker(&self) -> bool {
        self.is_dirty || self.has_preview
    }

    fn prepare_save(&mut self, context: &mut Context<'_, Self>) -> Option<Task<Result<(), String>>> {
        let (gate, outcome) = self.preparation.take()?;
        Some(context.background_spawn(async move {
            // A gate that was dropped is open too.
            let _opened = gate.await;
            outcome
        }))
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.saves += 1;
        if self.save_outcome.is_ok() {
            self.is_dirty = false;
            context.notify();
        }
        let outcome = self.save_outcome.clone();
        let Some(gate) = self.save_gate.take() else { return Task::ready(outcome) };
        context.background_spawn(async move {
            // A gate that was dropped is open too.
            let _opened = gate.await;
            outcome
        })
    }

    fn save_over(&mut self, decided: Option<FileFingerprint>, start: WritingStart, context: &mut Context<'_, Self>) -> Task<Result<DocumentSave, String>> {
        if let Some(mark) = self.disk_mark.filter(|mark| Some(*mark) != decided) {
            return Task::ready(Ok(DocumentSave::ChangedOnDisk(mark)));
        }
        self.disk_mark = None;
        if let Err(refusal) = start.begin() {
            return Task::ready(Err(refusal));
        }
        let saving = self.save(context);
        context.background_spawn(async move { saving.await.map(|()| DocumentSave::Saved) })
    }

    fn save_as(&mut self, target: SaveTarget, context: &mut Context<'_, Self>) -> Task<Result<DocumentSaveAs, String>> {
        if !target.may_replace && target.path.exists() {
            return Task::ready(Ok(DocumentSaveAs::FileExists));
        }
        let view = context.entity();
        let taken = move |app: &mut App| {
            view.update(app, |taken, taken_context| {
                taken.path = target.path;
                taken.is_file = true;
                taken.is_dirty = false;
                taken.saves += 1;
                taken_context.notify();
            });
        };
        let outcome = self.save_outcome.clone().map(|()| DocumentSaveAs::Written(Box::new(taken)));
        let Some(gate) = self.save_gate.take() else { return Task::ready(outcome) };
        context.spawn(async move |_, _| {
            // A gate that was dropped is open too.
            let _opened = gate.await;
            outcome
        })
    }

    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.text.clone()
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "saves": self.saves })
    }

    fn loss_on_closing(&self, _app: &App) -> Option<SharedString> {
        self.loss_on_closing.map(SharedString::from)
    }

    fn caret_position(&self) -> Option<TextPosition> {
        Some(self.caret)
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.caret = position;
        context.notify();
    }

    fn line_text(&self, line: LineIndex) -> Option<String> {
        self.lines.get(line.get()).cloned()
    }
}

/// Reports that `inserted` was inserted at `position` of the document at `path`, with the caret behind it, as a document editor does. The lines of the document
/// are empty, but for what stands before `position` in its own line.
pub(crate) fn report_insertion(app: &mut App, path: &Path, position: TextPosition, inserted: &str) {
    let before = ["\n".repeat(position.line.get()), "x".repeat(position.offset_in_line.get())].concat();
    let start = ByteOffset::new(before.len());
    let end = ByteOffset::new(before.len() + inserted.len());
    let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
    let (earlier, later) = (snapshot(&before), snapshot(&[before.as_str(), inserted].concat()));
    let change = TextChange { start, old_end: start, new_end: end };
    NavigationService::report_edit(app, path, &earlier, &later, change, later.position_of(end));
}
