//! Behavior tests from the sweep of letting documents follow changed files: questions Rustide asks by itself and files that come back
//! (specs/shell/changes-outside.md, OUTSIDE-020 to OUTSIDE-032; specs/shell/question-dialog.md, QUESTION-040 to QUESTION-043; specs/git/shared-behavior.md,
//! GITBASE-052; specs/git/git-changes.md, GITCHANGES-063).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
    time::Duration,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, VisualTestContext, Window,
    div,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, TextToChange};
use rustide_text::LineEnding;
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, DocumentView, Question, QuestionItem, QuestionService, StateRegistry, TextFromDisk, follow_changed_files,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::file_command_shell::FileCommandShell;

/// How long the user must have pressed nothing before a question Rustide asks by itself opens (QUESTION-040).
const QUIET: Duration = Duration::from_secs(2);

/// A document with text that follows changes on disk as the editor view does.
struct TextDocument {
    /// Its file.
    path: PathBuf,
    /// Its text.
    model: EditorModel,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl TextDocument {
    /// Creates a document for `path` with the text `text`.
    fn new(path: PathBuf, text: &str, context: &mut Context<'_, Self>) -> Self {
        Self { path, model: EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default()), focus_handle: context.focus_handle() }
    }
}

impl Focusable for TextDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

impl DocumentView for TextDocument {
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
        let _step = self.model.put_loaded_text(text.change, line_ending, "Load from Disk").map_err(|error| error.to_string())?;
        Ok(())
    }

    fn mark_file_missing(&mut self, _context: &mut Context<'_, Self>) {
        self.model.mark_modified();
    }
}

/// The shell with its main window open and active, in which nobody presses anything for a long time.
struct QuietShell {
    /// The shell with its documents.
    shell: FileCommandShell,
    /// Its main window.
    window: VisualTestContext,
    /// The folder of the files that change on disk.
    folder: TempDir,
}

impl QuietShell {
    /// Sets up the shell and its active main window.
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

    /// Opens a document for the file `name` with the text `text`, and writes that text to the disk.
    #[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
    fn open(&mut self, name: &str, text: &str) -> Entity<TextDocument> {
        let path = self.folder.path().join(name);
        fs::write(&path, text).expect("the file is written");
        let view = self.shell.context.new(|view_context| TextDocument::new(path, text, view_context));
        let entry = self.shell.context.read(|app| DocumentEntry::new(&view, app));
        self.shell.documents.update(&mut self.shell.context, |documents, documents_context| documents.open(entry, documents_context));
        self.shell.context.run_until_parked();
        view
    }

    /// Gives the document `view` an unsaved edit.
    #[expect(clippy::expect_used, reason = "a test edit that fails must fail the test")]
    fn edit(&self, view: &Entity<TextDocument>, text: &str) {
        self.shell.context.update(|app| view.update(app, |document, _| document.model.insert_text(text).expect("the edit works")));
    }

    /// Lets the files at `paths` change on disk and lets the documents follow them, without letting a quiet moment pass.
    fn follow(&self, paths: &[PathBuf]) {
        self.shell.context.update(|app| follow_changed_files(&self.shell.documents, paths, app));
        for _ in 0..5 {
            self.shell.context.run_until_parked();
            self.shell.context.executor().advance_clock(Duration::from_millis(10));
            self.window.run_until_parked();
        }
    }

    /// Lets `time` pass.
    fn pass(&self, time: Duration) {
        self.shell.context.executor().advance_clock(time);
        self.window.run_until_parked();
    }

    /// Returns the state of the open question.
    fn question(&self) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
    }
}

/// Returns a question of the kind `documents.save-changes` about `name`.
fn save_question(name: &str) -> Question {
    Question {
        kind: "documents.save-changes",
        origin: CommandOrigin::Rustide,
        title: "Save Changes".into(),
        text: "This file has unsaved changes.".into(),
        items: vec![QuestionItem::new(name)],
        note: None,
        labels: vec![("save", "Save".into()), ("cancel", "Cancel".into())],
    }
}

/// Covers OUTSIDE-021 and QUESTION-040: when the main window is active, the question about a file another program changed waits for a quiet moment
/// before it opens.
#[test]
fn follow_changed_files_when_the_window_is_active_should_wait_for_a_quiet_moment_before_asking() {
    // Arrange
    let mut shell = QuietShell::new();
    let view = shell.open("edited.txt", "one\ntwo\n");
    shell.edit(&view, "edited ");
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\nthree\n").expect("the file is changed on disk");

    // Act
    shell.follow(slice::from_ref(&path));
    let asked_at_once = shell.question().get("id").cloned();
    shell.pass(QUIET);
    let asked_after_quiet = shell.question().get("kind").cloned();

    // Assert
    assert_eq!(asked_at_once, Some(Value::Null), "nobody is asked before the quiet moment");
    assert_eq!(asked_after_quiet, Some(json!("documents.changed-on-disk")), "the question comes after the quiet moment");
}

/// Covers OUTSIDE-021, QUESTION-041 and QUESTION-042: while another question is open, the question about a changed file waits, and it is asked after
/// the other one is answered and the quiet moment has passed.
#[test]
fn follow_changed_files_when_another_question_is_open_should_ask_after_it_is_answered() {
    // Arrange
    let mut shell = QuietShell::new();
    let view = shell.open("edited.txt", "one\ntwo\n");
    shell.edit(&view, "edited ");
    let path = shell.folder.path().join("edited.txt");
    fs::write(&path, "one\nthree\n").expect("the file is changed on disk");
    let _asked = shell.shell.context.update(|app| QuestionService::ask(app, save_question("edited.txt"), |_, _| {})).expect("the save question opens");
    let number = shell.question().get("id").map_or_default(Value::to_string);

    // Act
    shell.follow(slice::from_ref(&path));
    let while_first_is_open = shell.question().get("kind").cloned();
    let answered = shell.shell.context.update(|app| {
        let arguments = CommandArguments::default().with("question", number).with("answer", "cancel");
        CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app)
    });
    shell.shell.context.run_until_parked();
    let after_answer = shell.question().get("id").cloned();
    shell.pass(QUIET);
    let asked_later = shell.question().get("kind").cloned();

    // Assert
    assert_eq!(while_first_is_open, Some(json!("documents.save-changes")), "the first question stays open");
    assert!(matches!(answered, CommandOutcome::Completed), "{answered:?}");
    assert_eq!(after_answer, Some(Value::Null), "no question opens before the quiet moment");
    assert_eq!(asked_later, Some(json!("documents.changed-on-disk")), "the waiting question is asked after the quiet moment");
}

/// Covers OUTSIDE-021 and QUESTION-041: files that wait for the quiet moment, however they were reported, are one question with one list.
#[test]
fn follow_changed_files_when_two_files_changed_should_gather_them_into_one_question() {
    // Arrange
    let mut shell = QuietShell::new();
    let first = shell.open("first.txt", "one\n");
    let second = shell.open("second.txt", "one\n");
    shell.edit(&first, "edited ");
    shell.edit(&second, "edited ");
    let first_path = shell.folder.path().join("first.txt");
    let second_path = shell.folder.path().join("second.txt");
    fs::write(&first_path, "two\n").expect("the first file is changed on disk");
    fs::write(&second_path, "two\n").expect("the second file is changed on disk");

    // Act
    shell.follow(slice::from_ref(&first_path));
    shell.follow(slice::from_ref(&second_path));
    let asked_at_once = shell.question().get("id").cloned();
    shell.pass(QUIET);
    let shown = shell.question();

    // Assert
    assert_eq!(asked_at_once, Some(Value::Null), "nobody is asked before the quiet moment");
    assert_eq!(shown.get("kind"), Some(&json!("documents.changed-on-disk")));
    assert_eq!(shown.get("itemCount"), Some(&json!(2)), "both files wait in one question: {shown}");
}

/// Covers OUTSIDE-032 and GITBASE-052: when a missing file comes back with the document's text, the document counts as saved and no question is asked.
#[test]
fn follow_changed_files_when_a_missing_file_comes_back_unchanged_should_mark_the_document_saved() {
    // Arrange
    let mut shell = QuietShell::new();
    let view = shell.open("note.txt", "keep me\n");
    let path = shell.folder.path().join("note.txt");
    fs::remove_file(&path).expect("the file is removed");
    shell.follow(slice::from_ref(&path));
    let modified_while_gone = shell.shell.context.read(|app| view.read(app).model.is_modified());
    fs::write(&path, "keep me\n").expect("the file comes back");

    // Act
    shell.follow(slice::from_ref(&path));
    let (text, is_modified) = shell.shell.context.read(|app| (view.read(app).model.snapshot().to_text(), view.read(app).model.is_modified()));

    // Assert
    assert!(modified_while_gone, "a document whose file is gone counts as changed");
    assert_eq!(text, "keep me\n");
    assert!(!is_modified, "the file came back with the document's text, so it counts as saved");
    assert_eq!(shell.question().get("id"), Some(&Value::Null), "no question is asked");
}
