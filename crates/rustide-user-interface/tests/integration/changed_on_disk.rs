//! Integration tests for letting open documents follow files that another program or a Git operation changed on disk (specs/shell/changes-outside.md,
//! OUTSIDE-010 to OUTSIDE-030; GITBASE-052; GITCHANGES-063).

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    slice,
    time::Duration,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, TestAppContext,
    VisualTestContext, Window, div,
};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, TextToChange};
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextEncoding};
use rustide_user_interface::{
    AgentConnections, AgentFolders, CommandDispatcher, DocumentEntry, DocumentView, DocumentWell, FolderPlace, SolutionService, StateRegistry, StatusMessage,
    SystemEncoding, TextFromDisk, follow_changed_files, register_shell_commands,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::file_command_shell::FileCommandShell;

/// What an agent is told about a file outside the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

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

    /// Returns what follows the files at `paths` changing on disk.
    fn follow(&self, paths: &[PathBuf]) {
        self.context.update(|app| follow_changed_files(&self.documents, paths, app));
        self.settle();
    }
}

/// Returns the text, whether it is modified, and its step names of `view`.
fn state_of(shell: &Shell, view: &Entity<NoteView>) -> (String, bool, Vec<&'static str>) {
    state_in(&shell.context, view)
}

/// Returns the text, whether it is modified, and its step names of `view`.
fn state_in(context: &TestAppContext, view: &Entity<NoteView>) -> (String, bool, Vec<&'static str>) {
    context.read(|app| {
        let note = view.read(app);
        (note.model.snapshot().to_text(), note.model.is_modified(), note.model.undo_step_names(0..9))
    })
}

/// Returns the `diskState` that the state `shell.documents` shows for the document at `path`.
fn disk_state(context: &TestAppContext, path: &Path) -> Option<String> {
    let state = context.read(|app| StateRegistry::read(app, "shell.documents"))?;
    let path_text = path.to_string_lossy();
    state
        .get("documents")?
        .as_array()?
        .iter()
        .find(|document| document.get("path").and_then(Value::as_str) == Some(path_text.as_ref()))
        .and_then(|document| document.get("diskState")?.as_str().map(str::to_owned))
}

/// A shell with its main window open and active, in which nobody presses anything.
struct QuietShell {
    /// The shell with its documents.
    shell: FileCommandShell,
    /// Its main window.
    window: VisualTestContext,
    /// The folder of the files that change on disk.
    folder: TempDir,
}

impl QuietShell {
    /// Sets up the shell, opens its active main window, and then nobody presses anything for a long time.
    #[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
    fn new() -> Self {
        let mut shell = FileCommandShell::new().expect("the shell is created");
        let mut window = shell.open_window();
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        let folder = tempfile::tempdir().expect("the temporary folder is created");
        let this = Self { shell, window, folder };
        this.shell.context.executor().advance_clock(Duration::from_secs(60));
        this.window.run_until_parked();
        this
    }

    /// Opens `path` in a document with the text `text`.
    fn open(&mut self, path: &Path, text: &str) -> Entity<NoteView> {
        open_note(&mut self.shell.context, &self.shell.documents, path, text)
    }

    /// Gives `view` an unsaved edit at its caret.
    #[expect(clippy::expect_used, reason = "a test edit that fails must fail the test")]
    fn edit(&self, view: &Entity<NoteView>, text: &str) {
        self.shell.context.update(|app| view.update(app, |note, _| note.model.insert_text(text).expect("the edit works")));
    }

    /// Lets the files at `paths` change on disk and lets the documents follow them, then lets a quiet moment pass.
    fn follow(&self, paths: &[PathBuf]) {
        self.follow_without_quiet(paths);
        self.pass_quiet();
    }

    /// Lets the files at `paths` change on disk and lets the documents follow them, without letting a quiet moment pass.
    fn follow_without_quiet(&self, paths: &[PathBuf]) {
        self.shell.context.update(|app| follow_changed_files(&self.shell.documents, paths, app));
        for _ in 0..5 {
            self.shell.context.run_until_parked();
            self.shell.context.executor().advance_clock(Duration::from_millis(10));
            self.window.run_until_parked();
        }
    }

    /// Lets every task finish that the last action started.
    fn settle(&self) {
        for _ in 0..5 {
            self.shell.context.run_until_parked();
            self.shell.context.executor().advance_clock(Duration::from_millis(50));
            self.window.run_until_parked();
        }
    }

    /// Lets a quiet moment pass, so that a question that waits opens.
    fn pass_quiet(&self) {
        self.shell.context.executor().advance_clock(Duration::from_secs(2));
        self.shell.context.run_until_parked();
        self.window.run_until_parked();
    }

    /// Returns the open question, or an empty value when none is open.
    fn question(&self) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
    }

    /// Gives the open question the answer `answer`, lets the answer be carried out, and lets a quiet moment pass.
    fn answer(&self, answer: &str) -> CommandOutcome {
        let number = self.question().get("id").map_or_default(Value::to_string);
        let arguments = CommandArguments::default().with("question", number).with("answer", answer);
        let outcome = self.shell.context.update(|app| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app));
        self.settle();
        self.pass_quiet();
        outcome
    }

    /// Gives the open question the answer `answer` for the agent of `connection`, for which Discard Unsaved Work is on. Returns the outcome and what the
    /// status bar says when the answer returns, which the agent's result carries. Nothing that the answer has left for later has happened yet.
    fn answer_for_agent(&self, connection: AgentConnectionId, answer: &str) -> (CommandOutcome, String) {
        let number = self.question().get("id").map_or_default(Value::to_string);
        let arguments = CommandArguments::default().with("question", number).with("answer", answer);
        self.shell.context.update(|app| {
            let names_on: BTreeSet<&'static str> = ["Discard Unsaved Work"].into_iter().collect();
            let give = |agent_app: &mut App| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, agent_app);
            let outcome = CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(Some(connection)), names_on, give);
            (outcome, StatusMessage::text(app).to_string())
        })
    }

    /// Returns the text, whether it is modified, and its step names of `view`.
    fn state_of(&self, view: &Entity<NoteView>) -> (String, bool, Vec<&'static str>) {
        state_in(&self.shell.context, view)
    }
}

/// Opens `path` in a note document with the text `text`, in `documents`.
fn open_note(context: &mut TestAppContext, documents: &Entity<DocumentWell>, path: &Path, text: &str) -> Entity<NoteView> {
    let model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let view = context.new(|view_context| NoteView { path: path.to_path_buf(), model, focus_handle: view_context.focus_handle() });
    let entry = context.read(|app| DocumentEntry::new(&view, app));
    documents.update(context, |well, documents_context| well.open(entry, documents_context));
    view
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

/// Covers ENCODING-020: a document whose editor does not remember how it was opened gets the text as it is found now.
#[test]
fn follow_changed_files_when_the_file_is_in_the_code_page_should_load_its_text() {
    // Arrange
    let mut shell = Shell::new();
    shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
    let path = shell.folder.path().join("note.txt");
    fs::write(&path, b"caf\xE9\n").expect("the file is written");
    let view = shell.open(&path, "one\n");

    // Act
    shell.follow(slice::from_ref(&path));

    // Assert
    assert_eq!(state_of(&shell, &view), ("caf\u{e9}\n".to_owned(), false, vec!["Load from Disk"]));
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
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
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
    let after_keep = shell.state_of(&view);
    let disk_after_keep = disk_state(&shell.shell.context, &path);

    // Act: Load from Disk
    shell.follow(slice::from_ref(&path));
    let loaded = shell.answer("load");
    let after_load = shell.state_of(&view);
    let disk_after_load = disk_state(&shell.shell.context, &path);
    shell.shell.context.update(|app| {
        let _was_undone = view.update(app, |note, _| note.model.undo()).expect("the step is taken");
    });
    let (after_undo, is_modified_after_undo) = shell.shell.context.read(|app| {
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
    assert_eq!(disk_after_keep.as_deref(), Some("same"), "the version on disk is the new base");
    assert!(!matches!(loaded, CommandOutcome::Failed { .. }), "{loaded:?}");
    assert_eq!(after_load, ("one\nthree\n".to_owned(), false, vec!["Load from Disk", "Typing"]), "the disk text replaces the edits as a step");
    assert_eq!(disk_after_load.as_deref(), Some("same"), "the document shows what is on disk");
    assert_eq!(after_undo, "edited one\ntwo\n", "Undo brings the edits back");
    assert!(is_modified_after_undo, "the restored edits are unsaved");
}

/// Covers OUTSIDE-020, OUTSIDE-022 and OUTSIDE-026: whenever the user types while the changed file is read, the document has unsaved edits and is treated so:
/// it keeps them, its versions differ, and the question comes. Only when the text of the disk was there before the typing is there nothing to ask.
#[test]
fn follow_changed_files_when_the_user_types_while_the_file_is_read_should_ask() {
    let mut early = 0;
    let mut wrong = Vec::new();
    for steps in 0..20 {
        // Arrange
        let mut shell = QuietShell::new();
        let path = shell.folder.path().join("typed.txt");
        fs::write(&path, "one\nthree\n").expect("the file is written");
        let view = shell.open(&path, "one\ntwo\n");
        shell.shell.context.update(|app| follow_changed_files(&shell.shell.documents, slice::from_ref(&path), app));
        for _ in 0..steps {
            shell.shell.context.executor().tick();
        }

        // Act
        let was_loaded = shell.state_of(&view).0.contains("three");
        shell.edit(&view, "typed ");
        shell.settle();
        shell.pass_quiet();

        let (text, is_modified, _) = shell.state_of(&view);
        assert!(is_modified && text.starts_with("typed ") && text.contains("three") == was_loaded, "after {steps} steps: {text:?}");
        if !was_loaded {
            early += 1;
            let seen = (disk_state(&shell.shell.context, &path), shell.question().get("kind").cloned());
            if seen != (Some("differs".to_owned()), Some(json!("documents.changed-on-disk"))) {
                wrong.push(format!("typed after {steps} steps: {seen:?}"));
            }
        }
    }

    // Assert
    assert!(early > 1, "the user never typed while the file was read");
    assert!(wrong.is_empty(), "nobody is asked about the other version:\n{}", wrong.join("\n"));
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

/// Covers QUESTION-043, OUTSIDE-100 and OUTSIDE-103: without a window nothing is asked, the document keeps its edits and its state says that the versions
/// differ, and the question comes once the main window is active.
#[test]
fn follow_changed_files_when_there_is_no_window_should_keep_the_question_until_the_window_is_active() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell is created");
    let folder = tempfile::tempdir().expect("the temporary folder is created");
    let path = folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = open_note(&mut shell.context, &shell.documents, &path, "one\ntwo\n");
    shell.context.update(|app| view.update(app, |note, _| note.model.insert_text("edited ").expect("the edit works")));
    fs::write(&path, "one\nthree\n").expect("the file is written");

    // Act: without a window
    shell.context.update(|app| follow_changed_files(&shell.documents, slice::from_ref(&path), app));
    for _ in 0..5 {
        shell.context.run_until_parked();
        shell.context.executor().advance_clock(Duration::from_millis(10));
    }
    shell.context.executor().advance_clock(Duration::from_secs(2));
    shell.context.run_until_parked();
    let question_without_window = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let state_without_window = (state_in(&shell.context, &view), disk_state(&shell.context, &path));

    // Act: a main window opens and becomes active, and a quiet moment passes
    let mut window = shell.open_window();
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    shell.context.executor().advance_clock(Duration::from_secs(2));
    window.run_until_parked();
    let question_with_window = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();

    // Assert
    assert_eq!(question_without_window.get("id"), Some(&Value::Null), "no question without a window");
    assert_eq!(state_without_window.0, ("edited one\ntwo\n".to_owned(), true, vec!["Typing"]), "the edits stay untouched");
    assert_eq!(state_without_window.1.as_deref(), Some("differs"), "the state says that the versions differ");
    assert_eq!(question_with_window.get("kind"), Some(&json!("documents.changed-on-disk")), "{question_with_window}");
    assert_eq!(question_with_window.get("itemCount"), Some(&json!(1)));
}

/// Covers QUESTION-041: when the document is closed while the question waits for a quiet moment, nobody is asked about it.
#[test]
fn follow_changed_files_when_the_document_is_closed_while_waiting_should_not_ask() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is written");
    shell.follow_without_quiet(slice::from_ref(&path));

    // Act
    let closed = shell.shell.documents.update(&mut shell.shell.context, |documents, documents_context| documents.close(&path, documents_context));
    shell.shell.context.run_until_parked();
    shell.pass_quiet();

    // Assert
    assert!(closed.is_ok(), "{closed:?}");
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "nobody is asked about a closed document");
}

/// Covers OUTSIDE-025 and QUESTION-041: when the document comes to hold the text on disk while the question waits, nobody is asked and it counts as saved.
#[test]
fn follow_changed_files_when_the_edits_come_to_match_the_disk_while_waiting_should_mark_it_saved_without_asking() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is written");
    shell.follow_without_quiet(slice::from_ref(&path));

    // Act
    shell.shell.context.update(|app| {
        view.update(app, |note, _| {
            let edit = TextEdit::new(ByteOffset::new(0)..note.model.snapshot().length(), "one\nthree\n");
            note.model.replace_text(vec![edit], None).expect("the text is replaced");
        });
    });
    shell.pass_quiet();
    shell.settle();

    // Assert
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "nobody is asked");
    let (text, is_modified, _steps) = shell.state_of(&view);
    assert_eq!((text.as_str(), is_modified), ("one\nthree\n", false), "the document counts as saved");
    assert_eq!(disk_state(&shell.shell.context, &path).as_deref(), Some("same"));
}

/// Covers OUTSIDE-025 and QUESTION-041: when another program writes what the document holds while the question waits, the document counts as saved and
/// nobody is asked.
#[test]
fn follow_changed_files_when_the_disk_comes_to_match_the_edits_while_waiting_should_mark_it_saved_without_asking() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is written");
    shell.follow_without_quiet(slice::from_ref(&path));

    // Act
    fs::write(&path, "edited one\ntwo\n").expect("the file is written");
    shell.follow(slice::from_ref(&path));

    // Assert
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "nobody is asked");
    let (text, is_modified, _steps) = shell.state_of(&view);
    assert_eq!((text.as_str(), is_modified), ("edited one\ntwo\n", false), "the document counts as saved");
    assert_eq!(disk_state(&shell.shell.context, &path).as_deref(), Some("same"));
}

/// Covers QUESTION-041: a file reported again while its question waits is listed once.
#[test]
fn follow_changed_files_when_the_same_file_is_reported_twice_while_waiting_should_list_it_once() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is written");
    shell.follow_without_quiet(slice::from_ref(&path));
    fs::write(&path, "one\nfour\n").expect("the file is written again");
    shell.follow_without_quiet(slice::from_ref(&path));

    // Act
    shell.pass_quiet();
    let shown = shell.question();

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("documents.changed-on-disk")), "{shown}");
    assert_eq!(shown.get("itemCount"), Some(&json!(1)), "the file is listed once: {shown}");
}

/// Covers OUTSIDE-021: the files of tabs in the background wait in the same question as those of the active tab.
#[test]
fn follow_changed_files_when_a_background_tab_changed_should_ask_about_it_too() {
    // Arrange
    let mut shell = QuietShell::new();
    let first = shell.folder.path().join("first.txt");
    let second = shell.folder.path().join("second.txt");
    fs::write(&first, "one\n").expect("the file is written");
    fs::write(&second, "one\n").expect("the file is written");
    let first_view = shell.open(&first, "one\n");
    let _second_view = shell.open(&second, "one\n");
    shell.edit(&first_view, "edited ");
    fs::write(&first, "two\n").expect("the file is changed on disk");
    let (_tabs, active) = shell.shell.tabs();
    assert_eq!(active.as_deref(), Some(second.as_path()), "the second document is the active one");

    // Act
    shell.follow(slice::from_ref(&first));
    let shown = shell.question();

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("documents.changed-on-disk")), "{shown}");
    assert_eq!(shown.get("itemCount"), Some(&json!(1)), "{shown}");
    assert_eq!(shown.pointer("/items/0/path"), Some(&json!(first.to_string_lossy().as_ref())));
}

/// Covers OUTSIDE-030 and OUTSIDE-100: a document whose file is gone says in the state `shell.documents` that the file is missing, and nobody is asked.
#[test]
fn follow_changed_files_when_the_file_is_gone_should_report_it_in_the_documents_state() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("gone.txt");
    fs::write(&path, "keep me\n").expect("the file is written");
    let _view = shell.open(&path, "keep me\n");
    fs::remove_file(&path).expect("the file is removed");

    // Act
    shell.follow(slice::from_ref(&path));

    // Assert
    assert_eq!(disk_state(&shell.shell.context, &path).as_deref(), Some("missing"));
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "no question is asked");
}

/// Covers OUTSIDE-023 and OUTSIDE-102: when an agent answers Keep My Edits, the question only closes and the versions go on differing.
#[test]
fn follow_changed_files_when_an_agent_keeps_the_edits_should_leave_the_versions_differing() {
    // Arrange
    let mut shell = QuietShell::new();
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is written");
    shell.follow(slice::from_ref(&path));
    let number = shell.question().get("id").map_or_default(Value::to_string);
    let arguments = CommandArguments::default().with("question", number).with("answer", "keep");

    // Act
    let outcome = shell.shell.context.update(|app| {
        let answer = |for_app: &mut App| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, for_app);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), answer)
    });
    shell.settle();
    shell.pass_quiet();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(disk_state(&shell.shell.context, &path).as_deref(), Some("differs"), "an agent decides nothing");
    assert_eq!(shell.state_of(&view), ("edited one\ntwo\n".to_owned(), true, vec!["Typing"]));
}

/// Covers OUTSIDE-105, MCPOPTIONS-055 and MCPOPTIONS-059: when an agent answers Load from Disk, the document in its folders is loaded, and the one outside
/// stays as it is, with its unsaved edits and its versions differing. The status bar, whose text the agent's result carries, names the file that was left
/// alone and says why, and nobody is asked again.
#[test]
fn follow_changed_files_when_an_agent_loads_from_disk_should_load_only_the_documents_in_its_folders() {
    // Arrange
    let mut shell = QuietShell::new();
    let connection = AgentConnectionId::new(1);
    let given = shell.folder.path().join("given");
    fs::create_dir_all(&given).expect("the folder is created");
    let (inside, outside) = (given.join("inside.txt"), shell.folder.path().join("outside.txt"));
    shell.shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(given.clone())]));
    let [inside_view, outside_view] = [&inside, &outside].map(|path| {
        fs::write(path, "one\ntwo\n").expect("the file is written");
        let view = shell.open(path, "one\ntwo\n");
        shell.edit(&view, "edited ");
        fs::write(path, "one\nthree\n").expect("the file is changed on disk");
        view
    });
    shell.follow(&[inside.clone(), outside.clone()]);
    let shown = shell.question();

    // Act
    let (outcome, said) = shell.answer_for_agent(connection, "load");
    shell.settle();
    shell.pass_quiet();

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(2)), "both files are asked about: {shown}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.state_of(&inside_view), ("one\nthree\n".to_owned(), false, vec!["Load from Disk", "Typing"]), "the agent may change it");
    assert_eq!(shell.state_of(&outside_view), ("edited one\ntwo\n".to_owned(), true, vec!["Typing"]), "the user's edits stay");
    let disk_states = [&inside, &outside].map(|path| disk_state(&shell.shell.context, path));
    assert_eq!(disk_states, [Some("same".to_owned()), Some("differs".to_owned())], "nothing is decided about the document that was left alone");
    let named = [&inside, &outside].map(|path| said.contains(path.to_string_lossy().as_ref()));
    assert_eq!((named, said.contains(OUTSIDE_REFUSAL)), ([false, true], true), "the agent is told which file was left alone and why: {said}");
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "nobody is asked again");
}

/// Covers OUTSIDE-105 and MCPOPTIONS-055: the text is replaced after the answer has returned, and still on behalf of the agent that gave it. When the agent may
/// not change the document any more by then, because its connection has ended and its folders with it, the document stays as it is.
#[test]
fn follow_changed_files_when_the_agent_is_gone_before_the_text_is_replaced_should_leave_the_document_as_it_is() {
    // Arrange
    let mut shell = QuietShell::new();
    let connection = AgentConnectionId::new(1);
    let path = shell.folder.path().join("edited.txt");
    shell.shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(shell.folder.path())]));
    fs::write(&path, "one\ntwo\n").expect("the file is written");
    let view = shell.open(&path, "one\ntwo\n");
    shell.edit(&view, "edited ");
    fs::write(&path, "one\nthree\n").expect("the file is changed on disk");
    shell.follow(slice::from_ref(&path));

    // Act
    let (outcome, said) = shell.answer_for_agent(connection, "load");
    shell.shell.context.update(|app| AgentConnections::end(app, connection));
    shell.settle();
    shell.pass_quiet();

    // Assert
    assert_eq!((outcome, said.contains(OUTSIDE_REFUSAL)), (CommandOutcome::Completed, false), "the agent may change the document when it answers: {said}");
    assert_eq!(shell.state_of(&view), ("edited one\ntwo\n".to_owned(), true, vec!["Typing"]), "the user's edits stay");
    assert_eq!(disk_state(&shell.shell.context, &path).as_deref(), Some("differs"), "nothing is decided about the document");
}
