//! Integration tests for letting open documents follow files that another program or a Git operation changed on disk (specs/shell/changes-outside.md,
//! OUTSIDE-010 to OUTSIDE-030; GITBASE-052; GITCHANGES-063).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
    time::Duration,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, TestAppContext, Window,
    div,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, TextToChange};
use rustide_text::LineEnding;
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, DocumentView, DocumentWell, SolutionService, StateRegistry, StatusMessage, TextFromDisk, follow_changed_files,
    register_shell_commands,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A document with text that follows changes on disk as the editor view does.
struct NoteView {
    /// Its file.
    path: PathBuf,
    /// Its text.
    model: EditorModel,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for NoteView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for NoteView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

impl DocumentView for NoteView {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.model.is_modified()
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn text_to_change(&self) -> Option<TextToChange> {
        Some(self.model.text_to_change())
    }

    fn takes_change(&self, change: &PreparedChange) -> bool {
        self.model.takes(change)
    }

    fn take_from_disk(&mut self, text: TextFromDisk, _context: &mut Context<'_, Self>) -> Result<(), String> {
        let line_ending = text.line_ending.unwrap_or(LineEnding::LineFeed);
        let _identifier = self.model.put_loaded_text(text.change, line_ending, "Load from Disk").map_err(|error| error.to_string())?;
        Ok(())
    }

    fn mark_file_missing(&mut self, _context: &mut Context<'_, Self>) {
        self.model.mark_modified();
    }
}

/// A shell with the document editors and the questions of the shell registered, and a temporary folder.
struct Shell {
    /// The application.
    context: TestAppContext,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The temporary folder.
    folder: TempDir,
}

impl Shell {
    /// Creates the shell with no documents open.
    ///
    /// # Panics
    ///
    /// Panics when the shell commands cannot be registered or the temporary folder cannot be created, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
    fn new() -> Self {
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let documents = context.update(|app| {
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).expect("the shell commands register");
            documents
        });
        let folder = tempfile::tempdir().expect("the temporary folder is created");
        Self { context, documents, folder }
    }

    /// Opens a document for `path` with the text `text`.
    fn open(&mut self, path: &Path, text: &str) -> Entity<NoteView> {
        let model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        let view = self.context.new(|view_context| NoteView { path: path.to_path_buf(), model, focus_handle: view_context.focus_handle() });
        let entry = self.context.read(|app| DocumentEntry::new(&view, app));
        self.documents.update(&mut self.context, |documents, documents_context| documents.open(entry, documents_context));
        view
    }

    /// Lets every task finish that was started by [`follow_changed_files`].
    fn settle(&self) {
        for _ in 0..5 {
            self.context.run_until_parked();
            self.context.executor().advance_clock(Duration::from_millis(50));
        }
        self.context.run_until_parked();
    }

    /// Returns the open question, or an empty value when none is open.
    fn question(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
    }

    /// Gives the open question the answer `answer`.
    fn answer(&self, answer: &str) -> CommandOutcome {
        let number = self.question().get("id").map_or_default(Value::to_string);
        let arguments = CommandArguments::default().with("question", number).with("answer", answer);
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app));
        self.settle();
        outcome
    }

    /// Returns what follows the files at `paths` changing on disk.
    fn follow(&self, paths: &[PathBuf]) {
        self.context.update(|app| follow_changed_files(&self.documents, paths, app));
        self.settle();
    }
}

/// Returns the text, whether it is modified, and its step names of `view`.
fn state_of(shell: &Shell, view: &Entity<NoteView>) -> (String, bool, Vec<&'static str>) {
    shell.context.read(|app| {
        let note = view.read(app);
        (note.model.snapshot().to_text(), note.model.is_modified(), note.model.undo_step_names(0..9))
    })
}

/// Covers OUTSIDE-011, OUTSIDE-016 and GITCHANGES-063: a clean document takes the text on disk as one "Load from Disk" step, and Undo brings the
/// discarded text back as an unsaved change.
#[test]
fn follow_changed_files_when_the_document_is_clean_should_load_the_disk_text_as_an_undoable_step() {
    // Arrange
    let mut shell = Shell::new();
    let path = shell.folder.path().join("note.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    fs::write(&path, "one\nthree\n").expect("the file is written");

    // Act
    shell.follow(slice::from_ref(&path));
    let (text, is_modified, steps) = state_of(&shell, &view);
    shell.context.update(|app| {
        let _was_undone = view.update(app, |note, _| note.model.undo()).expect("the step is taken");
    });
    let (undone_text, is_modified_after_undo) = shell.context.read(|app| {
        let note = view.read(app);
        (note.model.snapshot().to_text(), note.model.is_modified())
    });

    // Assert
    assert_eq!(text, "one\nthree\n", "the document shows what is on disk");
    assert!(!is_modified, "it counts as saved");
    assert_eq!(steps, ["Load from Disk"], "it is one step of its history");
    assert_eq!(undone_text, "one\ntwo\n", "Undo brings the discarded text back");
    assert!(is_modified_after_undo, "the restored text is unsaved");
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "no question is asked");
}

/// Covers OUTSIDE-030 and GITBASE-052: a document whose file is gone stays open with its text and counts as changed, and the status bar says so.
#[test]
fn follow_changed_files_when_the_file_is_gone_should_keep_the_text_and_mark_the_document_changed() {
    // Arrange
    let mut shell = Shell::new();
    let path = shell.folder.path().join("gone.txt");
    fs::write(&path, "keep me\n").expect("the file is written");
    let view = shell.open(&path, "keep me\n");
    fs::remove_file(&path).expect("the file is removed");

    // Act
    shell.follow(slice::from_ref(&path));
    let (text, is_modified, steps) = state_of(&shell, &view);
    let status = shell.context.read(|app| StatusMessage::text(app).to_string());

    // Assert
    assert_eq!(text, "keep me\n", "the text stays");
    assert!(is_modified, "it counts as changed so that it can be saved again");
    assert!(steps.is_empty(), "no step of its history was added");
    assert!(status.contains("gone.txt") && status.contains("no longer exists"), "the status bar says why: {status}");
}

/// Covers OUTSIDE-020, OUTSIDE-021, OUTSIDE-024 and GITBASE-052: a document with unsaved edits that differ from the disk keeps them and asks which
/// version to keep; Keep keeps the edits, and Load from Disk replaces them as a step Undo takes back.
#[test]
fn follow_changed_files_when_the_document_has_unsaved_edits_should_ask_and_keep_or_load() {
    // Arrange
    let mut shell = Shell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.context.update(|app| view.update(app, |note, _| note.model.insert_text("edited ").expect("the edit works")));
    fs::write(&path, "one\nthree\n").expect("the file is written");

    // Act: Keep My Edits
    shell.follow(slice::from_ref(&path));
    let shown = shell.question();
    let labels: Vec<String> =
        shown.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|answer| answer.get("label")?.as_str().map(str::to_owned)).collect();
    let answers = shown.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let keep_is_default =
        answers.iter().filter(|answer| answer.get("isDefault") == Some(&json!(true))).all(|answer| answer.get("label") == Some(&json!("Keep My Edits")));
    let kept = shell.answer("keep");
    let after_keep = state_of(&shell, &view);

    // Act: Load from Disk
    shell.follow(slice::from_ref(&path));
    let loaded = shell.answer("load");
    let after_load = state_of(&shell, &view);
    shell.context.update(|app| {
        let _was_undone = view.update(app, |note, _| note.model.undo()).expect("the step is taken");
    });
    let (after_undo, is_modified_after_undo) = shell.context.read(|app| {
        let note = view.read(app);
        (note.model.snapshot().to_text(), note.model.is_modified())
    });

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("documents.changed-on-disk")), "{shown}");
    assert_eq!(shown.get("title"), Some(&json!("Files Changed on Disk")));
    assert_eq!(labels, ["Load from Disk", "Keep My Edits"]);
    assert!(keep_is_default, "keeping the edits loses nothing and is the default: {answers:?}");
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert_eq!(shown.pointer("/items/0/path"), Some(&json!(path.to_string_lossy().as_ref())));
    assert!(matches!(kept, CommandOutcome::Completed), "{kept:?}");
    assert_eq!(after_keep, ("edited one\ntwo\n".to_owned(), true, vec!["Typing"]), "the edits stay");
    assert!(!matches!(loaded, CommandOutcome::Failed { .. }), "{loaded:?}");
    assert_eq!(after_load, ("one\nthree\n".to_owned(), false, vec!["Load from Disk", "Typing"]), "the disk text replaces the edits as a step");
    assert_eq!(after_undo, "edited one\ntwo\n", "Undo brings the edits back");
    assert!(is_modified_after_undo, "the restored edits are unsaved");
}

/// Covers OUTSIDE-025: a document with unsaved edits whose text is what the disk holds counts as saved without a question.
#[test]
fn follow_changed_files_when_the_dirty_text_equals_the_disk_should_mark_it_saved_without_asking() {
    // Arrange
    let mut shell = Shell::new();
    let path = shell.folder.path().join("same.txt");
    fs::write(&path, "same\n").expect("the file is written");
    let view = shell.open(&path, "");
    shell.context.update(|app| view.update(app, |note, _| note.model.insert_text("same\n").expect("the edit works")));
    assert!(state_of(&shell, &view).1, "it counts as changed before");

    // Act
    shell.follow(slice::from_ref(&path));
    let (text, is_modified, _) = state_of(&shell, &view);

    // Assert
    assert_eq!(text, "same\n");
    assert!(!is_modified, "it counts as saved");
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "no question is asked");
}
