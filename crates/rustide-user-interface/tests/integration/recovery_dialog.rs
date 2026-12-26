//! Integration tests for the dialog that offers unsaved work after a crash as the mouse uses it, and for editors that cannot take a text back
//! (specs/shell/recovering-unsaved-work.md, RECOVER-040 to RECOVER-045).

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

use gpui::{
    App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, Pixels, Point, Render, SharedString, Task,
    VisualTestContext, Window, div, point, px,
};
use rustide_commands::CommandOutcome;
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, TextToChange};
use rustide_text::{LineEnding, TextEncoding};
use rustide_theme::Theme;
use rustide_user_interface::{
    DocumentEditorFactory, DocumentEntry, DocumentView, RecoveredText, RecoveryService, SolutionState, UnsavedText, UnsavedWork,
    fixtures::{drag_column_line, drag_heading_before},
    register_document_editor, register_new_document_opener,
};
use rustide_workspace::{CopiedDocument, FileFingerprint, RecoveryStore, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    main_window::tooltip_after_resting_at,
    options_shell::{bounds_of, click, drawn},
};

/// The state with the copies.
const STATE: &str = "files.unsaved-work";

/// A document with a text, for files that end in `note`.
struct NoteView {
    /// Its file, or its identifier.
    path: PathBuf,
    /// Its name when it has no file.
    new_name: Option<SharedString>,
    /// Its text.
    model: EditorModel,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl NoteView {
    /// Creates the view of the file at `path`, or of a new document called `new_name`.
    fn new(path: PathBuf, new_name: Option<SharedString>, context: &Context<'_, Self>) -> Self {
        let text = fs::read_to_string(&path).unwrap_or_default();
        Self { path, new_name, model: EditorModel::new(&text, LineEnding::LineFeed, EditorSettings::default()), focus_handle: context.focus_handle() }
    }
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
        self.new_name.clone().unwrap_or_else(|| self.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into())
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        self.new_name.is_none()
    }

    fn is_dirty(&self) -> bool {
        self.model.is_modified()
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "text": self.model.snapshot().to_text() })
    }

    fn text_to_change(&self) -> Option<TextToChange> {
        Some(self.model.text_to_change())
    }

    fn takes_change(&self, change: &PreparedChange) -> bool {
        self.model.takes(change)
    }

    fn unsaved_text(&self) -> Option<UnsavedText> {
        let text = self.model.snapshot();
        Some(UnsavedText { text, encoding: TextEncoding::Utf8, line_ending: Some(LineEnding::LineFeed), disk_content: None })
    }

    fn recover_text(&mut self, text: RecoveredText, context: &mut Context<'_, Self>) -> Result<(), String> {
        let change = text.change.ok_or("no change was worked out")?;
        self.model.put_loaded_text(change, LineEnding::LineFeed, "Recover").map_err(|error| error.to_string())?;
        self.model.mark_modified();
        context.notify();
        Ok(())
    }
}

/// Returns a document at `path` whose changes were made to a file that held `base`.
fn changed_file(path: &Path, base: &str) -> CopiedDocument {
    CopiedDocument {
        path: Some(path.to_path_buf()),
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        encoding: TextEncoding::Utf8,
        line_ending: Some(LineEnding::LineFeed),
        base: Some(FileFingerprint::of(base.as_bytes())),
        solution: None,
    }
}

/// Leaves a copy of each of `documents` with its text behind, as a crash does, and starts a shell that offers them ([`shell_with_what_is_left`]).
///
/// # Panics
///
/// Panics when a copy cannot be written or the shell cannot be set up, which makes the test fail.
fn shell_after_a_crash(files: &SolutionOnDisk, documents: &[(CopiedDocument, &str)]) -> FileCommandShell {
    leave(files, documents);
    shell_with_what_is_left(files)
}

/// Leaves a copy of each of `documents` with its text behind, as a crash does.
///
/// # Panics
///
/// Panics when a copy cannot be written, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn leave(files: &SolutionOnDisk, documents: &[(CopiedDocument, &str)]) {
    let mut store = RecoveryStore::new(&files.key_folder());
    for (document, text) in documents {
        let id = store.open_copy();
        store.write(id, document, text, SystemTime::now()).expect("the copy is written");
    }
}

/// Starts a shell with a main window that offers the copies that were left behind. Files that end in `note` open in an editor with a text, and those that end
/// in `txt` in one without.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn shell_with_what_is_left(files: &SolutionOnDisk) -> FileCommandShell {
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let (solution, well) = (shell.solution.clone(), shell.documents.clone());
    shell.context.update(|app| {
        let open = Rc::new(|path: PathBuf, open_app: &mut App| {
            let view = open_app.new(|context| NoteView::new(path, None, context));
            DocumentEntry::new(&view, open_app)
        });
        let can_open = |path: &Path| path.extension().is_some_and(|extension| extension == "note");
        register_document_editor(app, DocumentEditorFactory { id: "note", can_open, open });
        let open_new = Rc::new(|identifier: PathBuf, name: SharedString, open_app: &mut App| {
            let view = open_app.new(|context| NoteView::new(identifier, Some(name), context));
            DocumentEntry::new(&view, open_app)
        });
        register_new_document_opener(app, open_new);
        SolutionState::start(app, Some(files.key_folder()));
        UnsavedWork::start(app, &solution, &well);
    });
    let mut main_window = shell.open_window();
    main_window.update(|window, _| window.activate_window());
    shell.context.update(RecoveryService::offer);
    shell.settle();
    shell
}

/// Returns the window of the dialog of `shell`.
///
/// # Panics
///
/// Panics when no window is open, which makes the test fail.
#[expect(clippy::expect_used, reason = "a dialog that does not open must fail the test that works in it")]
fn dialog_of(shell: &FileCommandShell) -> VisualTestContext {
    let window = *shell.context.windows().last().expect("a window is open");
    let dialog = VisualTestContext::from_window(window, &shell.context);
    dialog.run_until_parked();
    dialog
}

/// Returns the names of the copies that `shell` shows, each with whether it is ticked and whether it is selected.
fn rows(shell: &FileCommandShell) -> Vec<(String, bool, bool)> {
    let copies = shell.state(STATE).get("copies").and_then(Value::as_array).cloned().unwrap_or_default();
    let is = |copy: &Value, name: &str| copy.get(name) == Some(&json!(true));
    copies.iter().map(|copy| (copy.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(), is(copy, "isTicked"), is(copy, "isSelected"))).collect()
}

/// Returns the texts of the open documents of `shell`.
fn texts(shell: &FileCommandShell) -> Vec<String> {
    let documents = shell.state("shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    documents.iter().map(|document| document.pointer("/state/text").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Covers RECOVER-040, RECOVER-041 and RECOVER-045 with the mouse: a click on a row selects it, one on its box takes the tick away, one on the solution's box
/// does that there, and the button opens what is still ticked.
#[test]
fn simulate_click_when_the_dialog_is_open_should_choose_and_recover() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [one, other] = ["a.note", "b.note"].map(|name| files.write(name, "a line\n"));
    let with_solution = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&one, "a line\n") };
    let shell = shell_after_a_crash(&files, &[(with_solution, "mine\n"), (changed_file(&other, "a line\n"), "too\n")]);
    let mut dialog = dialog_of(&shell);
    let at_first = rows(&shell);

    // Act
    click(&mut dialog, "recovery-row-1-folder");
    let after_the_row = rows(&shell);
    click(&mut dialog, "recovery-row-0-check");
    let after_the_box = rows(&shell);
    click(&mut dialog, "recovery-solution");
    let solution = shell.state(STATE).pointer("/solution/isTicked").cloned();
    let recover = dialog_button(&mut dialog, "dialog-button-Recover");
    dialog.simulate_click(recover, Modifiers::none());
    shell.settle();

    // Assert
    let named = |ticks: [bool; 2], selected: usize| vec![("b.note".to_owned(), ticks[0], selected == 0), ("a.note".to_owned(), ticks[1], selected == 1)];
    assert_eq!((at_first, after_the_row, after_the_box), (named([true, true], 0), named([true, true], 1), named([false, true], 0)));
    assert_eq!(solution, Some(json!(false)));
    assert_eq!((texts(&shell), shell.context.windows().len()), (vec!["mine\n".to_owned()], 1));
    assert_eq!(rows(&shell), [("b.note".to_owned(), false, false)], "what was not ticked is kept");
}

/// Covers RECOVER-040, "its keys", with RECOVER-042 to RECOVER-044: the default button has the focus at first, Tab and the arrow keys go to the other one and
/// around, Space and Enter press the one with the focus, and Esc closes the dialog without deciding anything.
#[test]
fn simulate_keystrokes_when_a_button_has_the_focus_should_press_that_one() {
    let (recovered, declined, undecided) = ((vec!["mine\n".to_owned()], None), (Vec::new(), Some(json!(true))), (Vec::new(), Some(json!(false))));
    let cases = [
        ("space", &recovered),
        ("enter", &recovered),
        ("right space", &declined),
        ("tab enter", &declined),
        ("left enter", &declined),
        ("right left enter", &recovered),
        ("right ctrl-left enter", &declined),
        ("right up enter", &declined),
        ("escape", &undecided),
        ("right escape", &undecided),
    ];
    for (keys, expected) in cases {
        // Arrange
        let files = SolutionOnDisk::new();
        let path = files.write("a.note", "a line\n");
        let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
        let mut dialog = dialog_of(&shell);

        // Act
        dialog.simulate_keystrokes(keys);
        shell.settle();

        // Assert
        let is_declined = shell.state(STATE).pointer("/copies/0/isDeclined").cloned();
        assert_eq!((&(texts(&shell), is_declined), shell.context.windows().len()), (expected, 1), "keys: {keys}");
    }
}

/// Covers RECOVER-040, "its keys", with RECOVER-041 and RECOVER-045: Tab goes from the buttons around to the list and to the check box of the solution. In the
/// list the arrow keys select a row, Space turns its tick around, and Enter recovers what is ticked, as everywhere in the dialog.
#[test]
fn simulate_keystrokes_when_the_list_has_the_focus_should_choose_and_recover() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [one, other] = ["a.note", "b.note"].map(|name| files.write(name, "a line\n"));
    let with_solution = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&one, "a line\n") };
    let shell = shell_after_a_crash(&files, &[(with_solution, "mine\n"), (changed_file(&other, "a line\n"), "too\n")]);
    let mut dialog = dialog_of(&shell);
    let is_solution_ticked = || shell.state(STATE).pointer("/solution/isTicked").cloned();

    // Act
    dialog.simulate_keystrokes("tab tab down space");
    let after_the_row = (rows(&shell), is_solution_ticked());
    dialog.simulate_keystrokes("space up space tab space");
    let after_the_solution = (rows(&shell), is_solution_ticked());
    dialog.simulate_keystrokes("shift-tab enter");
    shell.settle();

    // Assert
    let named = |ticks: [bool; 2], selected: usize| vec![("b.note".to_owned(), ticks[0], selected == 0), ("a.note".to_owned(), ticks[1], selected == 1)];
    assert_eq!(after_the_row, (named([true, false], 1), Some(json!(true))));
    assert_eq!(after_the_solution, (named([false, true], 0), Some(json!(false))));
    assert_eq!((texts(&shell), shell.context.windows().len()), (vec!["mine\n".to_owned()], 1));
}

/// Covers RECOVER-041: a copy that is damaged is listed below the good one without a check box, and neither a click nor a key ticks it. Covers RECOVER-044 with
/// the mouse too: the button in the title bar closes the dialog, and nothing is decided.
#[test]
fn simulate_click_when_a_copy_is_damaged_should_not_tick_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [good, bad] = ["a.note", "b.note"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&bad, "a line\n"), "too\n")]);
    damage_copies(&files);
    leave(&files, &[(changed_file(&good, "a line\n"), "mine\n")]);
    let shell = shell_with_what_is_left(&files);
    let mut dialog = dialog_of(&shell);
    let remarks = || {
        let copies = shell.state(STATE).get("copies").and_then(Value::as_array).cloned().unwrap_or_default();
        copies.iter().map(|copy| (copy.get("remark").cloned().unwrap_or_default(), copy.get("isTicked") == Some(&json!(true)))).collect::<Vec<_>>()
    };
    let damaged = remarks().iter().position(|(remark, _)| remark == "damaged").expect("a damaged copy is listed");

    // Act
    let has_check = [damaged, 1 - damaged].map(|row| bounds_of(&mut dialog, &format!("recovery-row-{row}-check")).is_some());
    click(&mut dialog, &format!("recovery-row-{damaged}-remark"));
    dialog.simulate_keystrokes("shift-tab tab space");
    let ticks: Vec<bool> = remarks().iter().map(|(_, is_ticked)| *is_ticked).collect();
    click(&mut dialog, "dialog-close");
    shell.settle();

    // Assert
    assert_eq!(has_check, [false, true]);
    assert_eq!((ticks.get(damaged), ticks.len()), (Some(&false), 2));
    let copies = shell.state(STATE).get("copies").and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(copies.iter().all(|copy| copy.get("isDeclined") == Some(&json!(false))), "{copies:?}");
    assert_eq!((texts(&shell), shell.context.windows().len()), (Vec::new(), 1));
}

/// Overwrites every copy that was left behind for `files`, as a broken disk may.
///
/// # Panics
///
/// Panics when a copy cannot be written, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn damage_copies(files: &SolutionOnDisk) {
    for folder in fs::read_dir(RecoveryStore::new(&files.key_folder()).folder()).expect("there are copies").filter_map(Result::ok) {
        for file in fs::read_dir(folder.path()).expect("the folder can be read").filter_map(Result::ok) {
            let length = file.metadata().expect("the file is there").len();
            if length > 0 {
                fs::write(file.path(), vec![0; usize::try_from(length).unwrap_or_default()]).expect("the copy can be damaged");
            }
        }
    }
}

/// Covers RECOVER-040 and RECOVER-048: in every column a text that is cut off is shown whole while the pointer rests on it, and one that fits is not.
#[test]
fn simulate_mouse_move_when_a_text_is_cut_off_should_show_all_of_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a-rather-long-name.note", "another line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let mut dialog = dialog_of(&shell);
    let mut has_tooltip = |column: &str| {
        // Behind the check box that stands before the name.
        let cell = drawn(&mut dialog, &format!("recovery-row-0-{column}"));
        let position = point(cell.left() + px(40.0), cell.center().y);
        let is_shown = tooltip_after_resting_at(&mut dialog, position).is_some();
        assert_eq!(tooltip_after_resting_at(&mut dialog, Point::default()), None, "{column}: no tooltip shows away from the list");
        is_shown
    };

    for (column, narrow, wide) in [("name", "60", "300"), ("time", "60", "300"), ("remark", "60", "300"), ("folder", "160", "2000")] {
        // Act
        let shown = [narrow, wide].map(|width| {
            shell.run("recovery.set-column-width", &[("column", column), ("width", width)]);
            shell.settle();
            has_tooltip(column)
        });
        shell.run("recovery.set-column-width", &[("column", column), ("width", "100")]);

        // Assert
        assert_eq!(shown, [true, false], "column: {column}");
    }
}

/// Returns the middle of the button with the debug selector `selector`.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::expect_used, reason = "a button that is not drawn must fail the test that presses it")]
fn dialog_button(dialog: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    dialog.debug_bounds(selector).expect("the button is drawn").center()
}

/// Covers RECOVER-042: a copy whose text the editor does not take stays, and the status bar says which one it is and why. The others are opened all the same.
#[test]
fn recover_when_an_editor_cannot_take_the_text_should_keep_the_copy_and_say_why() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [good, bad] = ["a.note", "b.txt"].map(|name| files.write(name, "a line\n"));
    let new = CopiedDocument { path: None, name: "New 1".to_owned(), base: None, ..changed_file(&good, "") };
    let shell = shell_after_a_crash(&files, &[(changed_file(&good, "a line\n"), "mine\n"), (changed_file(&bad, "a line\n"), "too\n"), (new, "new\n")]);

    // Act
    shell.run("recovery.recover", &[]);
    shell.settle();

    // Assert
    let mut open = texts(&shell);
    open.sort();
    assert_eq!(open, [String::new(), "mine\n".to_owned(), "new\n".to_owned()]);
    assert_eq!(shell.status(), "b.txt could not be recovered: This document has no text that can be changed. Its copy is kept.");
    assert_eq!(rows(&shell), [("b.txt".to_owned(), false, false)]);
}

/// A document whose file is never read to its end, as one on a computer that does not answer.
struct WaitingView {
    /// Its file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for WaitingView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WaitingView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

impl DocumentView for WaitingView {
    fn title(&self) -> SharedString {
        "waiting".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "text": "waiting" })
    }

    fn is_loading(&self) -> bool {
        true
    }
}

/// Covers RECOVER-042: a file that takes long to open keeps no other document from coming back.
#[test]
fn recover_when_one_file_does_not_load_should_open_the_others() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [waiting, good] = ["a.waiting", "b.note"].map(|name| files.write(name, "a line\n"));
    let shell = shell_after_a_crash(&files, &[(changed_file(&waiting, "a line\n"), "slow\n"), (changed_file(&good, "a line\n"), "mine\n")]);
    shell.context.update(|app| {
        let open = Rc::new(|path: PathBuf, open_app: &mut App| {
            let view = open_app.new(|context| WaitingView { path, focus_handle: context.focus_handle() });
            DocumentEntry::new(&view, open_app)
        });
        let can_open = |path: &Path| path.extension().is_some_and(|extension| extension == "waiting");
        register_document_editor(app, DocumentEditorFactory { id: "waiting", can_open, open });
    });

    // Act
    shell.run("recovery.recover", &[]);
    shell.settle();

    // Assert
    let mut open = texts(&shell);
    open.sort();
    assert_eq!(open, ["mine\n", "waiting"], "the document whose file was read is not there");
}

/// Covers RECOVER-042 and RECENTSLN-008: the solution that is recovered opens beside every document, whether one was open before or not and whether that one
/// has changes. Nothing is asked, and nothing closes.
#[test]
fn recover_when_the_solution_is_ticked_should_ask_nothing_and_keep_every_document() {
    for (was_open, is_changed) in [(false, false), (true, false), (true, true)] {
        // Arrange
        let files = SolutionOnDisk::new();
        let [recovered, before] = ["Shop/a.note", "started-with.txt"].map(|name| files.write(name, "a line\n"));
        fs::write(files.solution_path(), "<Solution />").expect("the solution can be written");
        let with_solution = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&recovered, "a line\n") };
        let new = CopiedDocument { path: None, name: "New 1".to_owned(), base: None, ..changed_file(&recovered, "") };
        let shell = shell_after_a_crash(&files, &[(with_solution, "mine\n"), (new, "new\n")]);
        if was_open {
            shell.open(&before.to_string_lossy());
        }
        if is_changed {
            shell.change(&before);
        }

        // Act
        shell.run("recovery.recover", &[]);
        shell.settle();

        // Assert
        let case = format!("a file was open: {was_open}, changed: {is_changed}");
        let mut open = texts(&shell);
        open.sort();
        let expected = if was_open { vec!["", "mine\n", "new\n"] } else { vec!["mine\n", "new\n"] };
        assert_eq!(open, expected, "{case}");
        assert_eq!(shell.state("shell.question").get("id").filter(|id| !id.is_null()), None, "{case}: nothing is asked");
        let is_open = shell.context.read(|app| shell.solution.read(app).session().is_some() || shell.solution.read(app).is_loading());
        assert!(is_open, "{case}: the solution opens, status: {}", shell.status());
        assert_eq!(shell.changes_and_saves(&before), was_open.then_some((is_changed, 0)), "{case}");
    }
}

/// Covers RECENTSLN-008 and RECENTSLN-009 for a file that was never saved: another solution opens only after the question about it, and Don't Save closes it.
#[test]
fn open_project_solution_when_a_new_document_has_a_text_should_ask_and_close_it_after_dont_save() {
    // Arrange
    let files = SolutionOnDisk::new();
    let new = CopiedDocument { path: None, name: "New 1".to_owned(), base: None, ..changed_file(Path::new("New 1"), "") };
    let shell = shell_after_a_crash(&files, &[(new, "new\n")]);
    shell.run("recovery.recover", &[]);
    shell.settle();
    let other = files.write("Other/Sample.slnx", "<Solution />");

    // Act
    shell.run("file.open-project-solution", &[("path", &other.to_string_lossy())]);
    let question = shell.state("shell.question");
    let open_while_asked = texts(&shell);
    let number = question.get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", "dont-save")]);

    // Assert
    assert_eq!(question.pointer("/items/0/text"), Some(&json!("New 1*")), "{question}");
    assert_eq!((open_while_asked, texts(&shell)), (vec!["new\n".to_owned()], Vec::new()));
}

/// Covers RECOVER-043, RECOVER-044 and RECOVER-062: the commands of the dialog say so when it is not open, and when what they name is not there.
#[test]
fn run_when_nothing_is_offered_should_fail_and_say_so() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.note", "a line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);

    // Act
    let wrong = [("recovery.select-copy", "0"), ("recovery.toggle-copy", "2"), ("recovery.toggle-copy", "one")].map(|(id, row)| shell.run(id, &[("row", row)]));
    let no_solution = shell.run("recovery.toggle-solution", &[]);
    shell.run("recovery.close", &[]);
    let closed = ["recovery.close", "recovery.decline", "recovery.recover", "recovery.toggle-solution"].map(|id| shell.run(id, &[]));
    fs::remove_dir_all(RecoveryStore::new(&files.key_folder()).folder()).expect("the copies can be deleted");
    shell.run("file.recover-unsaved-work", &[]);
    shell.settle();

    // Assert
    let failed = |message: &str| CommandOutcome::Failed { message: message.to_owned() };
    assert_eq!(wrong, ["There is no row 0.", "There is no row 2.", "one is not the number of a row."].map(failed));
    assert_eq!(no_solution, failed("No solution is offered."));
    assert_eq!(closed, [(); 4].map(|()| failed("No unsaved work is offered now.")));
    assert_eq!(shell.status(), "There is no unsaved work to recover.");
    assert_eq!(rows(&shell), Vec::new());
}

/// Covers RECOVER-042: a document that is closed before it has the text of its copy loses nothing: the copy is kept, and the status bar says so.
#[test]
fn recover_when_the_document_is_closed_before_it_is_read_should_keep_the_copy_and_say_so() {
    // Arrange
    let files = SolutionOnDisk::new();
    let waiting = files.write("a.waiting", "a line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&waiting, "a line\n"), "slow\n")]);
    open_waiting_files_slowly(&shell);
    shell.run("recovery.recover", &[]);
    shell.settle();
    let before = shell.status();

    // Act
    shell.context.update(|app| shell.documents.update(app, |documents, context| documents.close(&waiting, context))).expect("the document is open");
    shell.settle();

    // Assert
    assert!(!before.contains("recovered"), "nothing is decided yet: {before}");
    assert_eq!(shell.status(), "a.waiting could not be recovered: it was closed. Its copy is kept.");
    assert_eq!(rows(&shell), [("a.waiting".to_owned(), false, false)]);
}

/// Lets files that end in `waiting` open in an editor of `shell` that never has read them.
fn open_waiting_files_slowly(shell: &FileCommandShell) {
    shell.context.update(|app| {
        let open = Rc::new(|path: PathBuf, open_app: &mut App| {
            let view = open_app.new(|context| WaitingView { path, focus_handle: context.focus_handle() });
            DocumentEntry::new(&view, open_app)
        });
        let can_open = |path: &Path| path.extension().is_some_and(|extension| extension == "waiting");
        register_document_editor(app, DocumentEditorFactory { id: "waiting", can_open, open });
    });
}

/// Returns the ids of the columns that the state of `shell` has, left to right.
fn columns(shell: &FileCommandShell) -> Vec<String> {
    let listed = shell.state(STATE).get("columns").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().map(|column| column.get("column").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Returns how wide the state of `shell` says that the column `id` is, or null when it takes the rest.
fn width_in_state(shell: &FileCommandShell, id: &str) -> Value {
    shell.state(STATE).pointer(&format!("/columnWidths/{id}")).cloned().unwrap_or_else(|| json!("missing"))
}

/// Covers RECOVER-048 and LISTCOL-001: however wide the other columns are, the folder can still be read, and the list is moved to the side for them.
#[test]
fn render_when_other_columns_are_wide_should_keep_the_folder_readable() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.note", "a line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let mut dialog = dialog_of(&shell);

    // Act
    let outcome = shell.run("recovery.set-column-width", &[("column", "name"), ("width", "900")]);
    dialog.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let readable = px(Theme::dark().metrics.recovery_folder_minimum_width.get());
    let (list, folder) = (drawn(&mut dialog, "recovery-list"), drawn(&mut dialog, "recovery-heading-folder"));
    assert!(folder.size.width >= readable, "{folder:?}");
    assert!(folder.right() > list.right(), "the list does not squeeze its columns into its width: {folder:?} in {list:?}");
}

/// Covers RECOVER-048, LISTCOL-001, LISTCOL-002, LISTCOL-010 and LISTCOL-012: what the mouse does with the headings is told by the state, and the next dialog
/// has it too.
#[test]
fn simulate_mouse_move_when_headings_are_dragged_should_keep_the_arrangement_for_the_next_dialog() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.note", "a line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let mut dialog = dialog_of(&shell);
    let at_first = (columns(&shell), width_in_state(&shell, "folder"));

    // Act
    let width = drag_column_line(&mut dialog, "recovery", "name", 40.0);
    let wider = width_in_state(&shell, "name");
    drag_heading_before(&mut dialog, "recovery", "time", "name");
    let order = columns(&shell);
    shell.run("recovery.close", &[]);
    shell.settle();
    let closed = columns(&shell);
    shell.run("file.recover-unsaved-work", &[]);
    shell.settle();

    // Assert
    assert_eq!(at_first, (["name", "folder", "time", "remark"].map(str::to_owned).to_vec(), Value::Null));
    assert!(width > px(Theme::dark().metrics.recovery_name_width.get()), "{width}");
    assert_eq!(wider, json!(usize::from(width.round())));
    assert_eq!(order, ["time", "name", "folder", "remark"]);
    assert_eq!(closed, Vec::<String>::new(), "a closed dialog has no columns");
    assert_eq!((columns(&shell), width_in_state(&shell, "name")), (order, wider));
}

/// Covers RECOVER-048 and LISTCOL-011: the commands arrange the columns, and refuse what is no column and no width.
#[test]
fn column_commands_when_run_should_arrange_the_columns_or_say_why_not() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.note", "a line\n");
    let shell = shell_after_a_crash(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);

    // Act
    let done = [
        shell.run("recovery.move-column", &[("column", "remark"), ("before", "name")]),
        shell.run("recovery.set-column-width", &[("column", "folder"), ("width", "10")]),
    ];
    let refused =
        [shell.run("recovery.move-column", &[("column", "size")]), shell.run("recovery.set-column-width", &[("column", "folder"), ("width", "wide")])];

    // Assert
    assert_eq!(done, [const { CommandOutcome::Completed }; 2]);
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(columns(&shell), ["remark", "name", "folder", "time"]);
    let narrowest = f64::from(Theme::dark().metrics.recovery_folder_minimum_width.get());
    assert_eq!(width_in_state(&shell, "folder").as_f64(), Some(narrowest), "no column gets narrower than its line can be dragged");
}
