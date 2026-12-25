//! Integration tests for the next statement of a paused program (DEBUGRUN-040, DEBUGRUN-041, DEBUGRUN-043, DEBUGRUN-044, DEBUGRUN-045): the shell of the
//! debugging tests with the text editor, so that the document, its caret and its mark are those that a user gets. What a mark looks like is tested with the
//! text editor; here only that it is there, in the colors of the theme.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::VisualTestContext;
use rustide_commands::CommandArguments;
use rustide_editor_view::register_text_editor;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{DebugService, active_document, to_color};
use serde_json::{Value, json};

use crate::debugging_shell::{CONTINUE, DebuggingShell, STEP_OVER, STOP_DEBUGGING};

/// The state that tells the next statement (DEBUGRUN-045).
pub(crate) const NEXT_STATEMENT: &str = "debug.next-statement";

/// The text of the file in which the program of these tests pauses. Its seventh and eighth line are statements that begin at the ninth column.
const CART: &str = "namespace Shop;\n\nclass Cart\n{\n    decimal Total()\n    {\n        var total = Sum(prices);\n        return total;\n    }\n}\n";

/// Where the statement of the seventh line is, as the debugger tells it: the lines and columns of its beginning and of its end.
pub(crate) const SEVENTH: [u32; 4] = [7, 9, 7, 33];

/// Where the statement of the eighth line is.
pub(crate) const EIGHTH: [u32; 4] = [8, 9, 8, 22];

/// Returns a frame of the call stack as the protocol writes it, at `place` of the file at `path` if there is one.
pub(crate) fn frame_at(path: Option<&Path>, place: [u32; 4]) -> Value {
    let [line, column, end_line, end_column] = place;
    let mut frame =
        json!({"id": 10, "name": "Shop.Cart.Total()", "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "moduleId": "m"});
    if let (Some(file), Some(fields)) = (path, frame.as_object_mut()) {
        fields.insert("source".to_owned(), json!({"name": "Cart.cs", "path": file.to_string_lossy()}));
    }
    frame
}

/// The debugging shell with the text editor and the source file `Cart.cs`.
pub(crate) struct StatementShell {
    /// The shell.
    pub(crate) debugging: DebuggingShell,
    /// The path of `Cart.cs`.
    pub(crate) cart: PathBuf,
}

impl StatementShell {
    /// Sets up the shell. The text editor opens every file, as it does in Rustide.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let debugging = DebuggingShell::new()?;
        debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        let cart = debugging.shell.path_of("Cart.cs");
        fs::write(&cart, CART).map_err(|error| error.to_string())?;
        Ok(Self { debugging, cart })
    }

    /// Makes the debugger tell that a paused program is at `place` of `Cart.cs`.
    pub(crate) fn set_place(&self, place: [u32; 4]) {
        self.debugging.fake_adapter.set_frames(vec![frame_at(Some(&self.cart), place)]);
    }

    /// Returns the state of the next statement.
    pub(crate) fn statement(&self) -> Value {
        self.debugging.shell.state(NEXT_STATEMENT)
    }

    /// Returns what the state tells of a statement at `place` of `Cart.cs` that is marked or not.
    pub(crate) fn told(&self, place: [u32; 4], is_marked: bool) -> Value {
        let [line, column, end_line, end_column] = place;
        json!({"path": self.cart.to_string_lossy(), "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "isMarked": is_marked})
    }

    /// Waits until the state of the next statement is `expected`, and returns whether that happened in time.
    pub(crate) fn wait_for(&self, expected: &Value) -> bool {
        self.debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT) == *expected)
    }

    /// Waits until the state of the next statement is `expected` with the time of the last step beside it, which is at least one millisecond
    /// (DEBUGRUN-042, DEBUGRUN-045), and returns the time; `None` when that did not happen in time.
    pub(crate) fn wait_for_with_time(&self, expected: &Value) -> Option<u64> {
        let time_beside = |mut state: Value| {
            let time = state.as_object_mut()?.remove("elapsedMilliseconds")?.as_u64()?;
            (state == *expected && time > 0).then_some(time)
        };
        self.debugging.shell.wait_until_shown(|waiting| time_beside(waiting.state(NEXT_STATEMENT)).is_some());
        time_beside(self.statement())
    }

    /// Waits until the state of the next statement has a reason, and returns it; empty when none came in time.
    pub(crate) fn wait_for_reason(&self) -> String {
        let reason = |state: &Value| state.get("reason").and_then(Value::as_str).map(str::to_owned);
        self.debugging.shell.wait_until_shown(|waiting| reason(&waiting.state(NEXT_STATEMENT)).is_some());
        reason(&self.statement()).unwrap_or_default()
    }

    /// Returns the file of the document in front with the line and the byte in it at which its caret is, both counted from zero; `None` when no document
    /// is open or the one in front has no caret.
    pub(crate) fn caret(&self) -> Option<(PathBuf, usize, usize)> {
        self.debugging.shell.context.read(|app| {
            let entry = active_document(app)?;
            let caret = entry.caret_position(app)?;
            Some((entry.path().to_path_buf(), caret.line.get(), caret.offset_in_line.get()))
        })
    }

    /// Runs the command `id` with the path of `Cart.cs`.
    pub(crate) fn run_on_cart(&self, id: &'static str) {
        let arguments = CommandArguments::default().with("path", self.cart.to_string_lossy());
        self.debugging.shell.run_with(id, &arguments);
        self.debugging.shell.settle();
    }
}

/// Returns how many quads `window` has painted in `color` of the theme, after drawing what there is to draw.
pub(crate) fn painted_in(window: &mut VisualTestContext, color: fn(&ThemeColors) -> ThemeColor) -> usize {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
    let wanted = to_color(color(&Theme::dark().colors));
    window.update(|drawn, _| drawn.painted_quads()).iter().filter(|quad| quad.background.as_solid() == Some(wanted)).count()
}

/// Covers DEBUGRUN-040, DEBUGRUN-044 and DEBUGRUN-045: when the program pauses, the document of the next statement comes to the front with the caret at
/// the statement, the statement is marked once the document has loaded, and the state tells the place as the debugger counts it.
#[test]
fn pause_when_the_debugger_tells_the_place_should_show_the_document_with_the_caret_and_the_mark() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place(SEVENTH);
    let before = shell.statement();

    // Act
    let program = shell.debugging.start_running().expect("the program runs");
    let while_running = (shell.statement(), shell.caret());
    program.pause("breakpoint");
    let is_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Assert
    assert_eq!((before, while_running), (json!({}), (json!({}), None)));
    assert!(is_marked, "the statement is not marked: {}", shell.statement());
    assert_eq!(shell.caret(), Some((shell.cart, 6, 8)));
}

/// Covers DEBUGRUN-040: the document comes to the front once for each pause. What the session tells its observers later in the same pause does not bring
/// back a document that the user has closed.
#[test]
fn pause_when_the_session_tells_more_in_the_same_pause_should_not_show_the_document_again() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    shell.run_on_cart("window.close-document");

    // Act
    shell.debugging.shell.context.update(|app| DebugService::global(app).update(app, |_, context| context.notify()));
    shell.debugging.shell.settle();

    // Assert
    assert!(was_marked, "the statement was not marked: {}", shell.statement());
    assert_eq!((shell.statement(), shell.caret()), (shell.told(SEVENTH, false), None));
}

/// Covers DEBUGRUN-040 and DEBUGRUN-043: each pause shows its own next statement, so a step moves the mark and the caret.
#[test]
fn step_when_the_program_pauses_again_should_move_the_mark_and_the_caret() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Act
    shell.set_place(EIGHTH);
    shell.debugging.shell.run(STEP_OVER);
    let is_marked = shell.wait_for_with_time(&shell.told(EIGHTH, true)).is_some();

    // Assert
    assert!(was_marked && is_marked, "the statement is not marked: {}", shell.statement());
    assert_eq!(shell.caret(), Some((shell.cart, 7, 8)));
}

/// Covers DEBUGRUN-040 and DEBUGRUN-043: the statement has the fill of the next statement and the arrow beside its line while the program is paused, and
/// neither when the program runs on or the session has ended.
#[test]
fn continue_and_stop_when_the_program_is_not_paused_any_more_should_take_the_mark_away() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    let fill: fn(&ThemeColors) -> ThemeColor = |colors| colors.next_statement_fill;
    shell.set_place(SEVENTH);
    let program = shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let painted_paused = (painted_in(&mut window, fill), window.debug_bounds("editor-mark-icon-7").is_some());

    // Act
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.wait_for(&json!({}));
    let painted_running = (painted_in(&mut window, fill), window.debug_bounds("editor-mark-icon-7").is_some());
    program.pause("breakpoint");
    let is_marked_again = shell.wait_for_with_time(&shell.told(SEVENTH, true)).is_some();
    let painted_again = painted_in(&mut window, fill);
    shell.debugging.shell.run(STOP_DEBUGGING);
    let has_ended = shell.debugging.wait_for_session("stopped") && shell.wait_for(&json!({}));
    let painted_ended = (painted_in(&mut window, fill), window.debug_bounds("editor-mark-icon-7").is_some());

    // Assert
    assert!(was_marked && has_run_on && is_marked_again && has_ended, "state: {}", shell.statement());
    assert_eq!((painted_paused, painted_again), ((1, true), 1));
    assert_eq!((painted_running, painted_ended), ((0, false), (0, false)));
}

/// Covers FILECMD-049 for the mark: a document that is saved to another file while the program is paused is not about the statement any more, so the mark goes
/// and does not stay behind when the program runs on.
#[test]
fn save_as_when_the_document_has_the_mark_should_take_it_away() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    let fill: fn(&ThemeColors) -> ThemeColor = |colors| colors.next_statement_fill;
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let painted_before = painted_in(&mut window, fill);
    let copy = shell.cart.with_file_name("Copy.cs");

    // Act
    shell.debugging.shell.run_with("file.save-as", &CommandArguments::default().with("path", copy.to_string_lossy()));
    let is_unmarked = shell.wait_for(&shell.told(SEVENTH, false));
    let painted_after = painted_in(&mut window, fill);

    // Assert
    assert_eq!(shell.caret().map(|(path, ..)| path), Some(copy));
    assert_eq!((was_marked, painted_before, is_unmarked, painted_after), (true, 1, true, 0));
}

/// Covers DEBUGRUN-044 with DEBUGRUN-035: the mark is set on the text and moves with it, so a line that the user inserts above the statement moves the
/// arrow down by one line, while the state goes on telling the place as the debugger told it.
#[test]
fn insert_text_when_a_line_is_inserted_above_the_statement_should_move_the_mark_with_the_text() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    let fill: fn(&ThemeColors) -> ThemeColor = |colors| colors.next_statement_fill;
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let painted_before = painted_in(&mut window, fill);
    let arrows_before = ["editor-mark-icon-7", "editor-mark-icon-8"].map(|selector| window.debug_bounds(selector).is_some());

    // Act
    shell.debugging.shell.run("editor.caret-document-start");
    let inserting = shell.debugging.shell.run_with("editor.insert-text", &CommandArguments::default().with("text", "\n"));
    let painted_after = painted_in(&mut window, fill);
    let arrows_after = ["editor-mark-icon-7", "editor-mark-icon-8"].map(|selector| window.debug_bounds(selector).is_some());

    // Assert
    assert!(was_marked, "the statement was not marked: {}, inserting: {inserting:?}", shell.statement());
    assert_eq!((painted_before, arrows_before), (1, [true, false]));
    assert_eq!((painted_after, arrows_after), (1, [false, true]), "inserting: {inserting:?}");
    assert_eq!(shell.statement(), shell.told(SEVENTH, true));
}

/// Covers DEBUGRUN-044 and DEBUGRUN-045: when the debugger tells no place, nothing is opened or marked, and the state and the status bar say why.
#[test]
fn pause_when_the_debugger_tells_no_place_should_say_why_and_open_nothing() {
    let without_source = vec![frame_at(None, [0, 0, 0, 0])];
    let cases = [("the newest frame has no source file", Some(without_source), "no source file"), ("no frame is listed", None, "no call")];
    for (case, frames, expected) in cases {
        // Arrange
        let shell = StatementShell::new().expect("the shell can be set up");
        if let Some(listed) = frames {
            shell.debugging.fake_adapter.set_frames(listed);
        }

        // Act
        shell.debugging.start_paused().expect("the program pauses");
        let reason = shell.wait_for_reason();

        // Assert
        assert!(reason.contains(expected), "case: {case}: {}", shell.statement());
        assert_eq!(shell.statement(), json!({"reason": reason}), "case: {case}");
        assert_eq!((shell.debugging.shell.status_bar(), shell.caret()), (reason, None), "case: {case}");
    }
}

/// Covers DEBUGRUN-044: when the debugger refuses to list the frames, the state and the status bar say so with the debugger's words.
#[test]
fn pause_when_the_debugger_refuses_the_frames_should_say_so() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.refuse("stackTrace", "the thread has ended");

    // Act
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();

    // Assert
    assert!(reason.contains("the thread has ended"), "{}", shell.statement());
    assert_eq!(shell.statement(), json!({"reason": reason}));
    assert_eq!(shell.debugging.shell.status_bar(), reason);
}

/// Covers DEBUGRUN-056 with DEBUGRUN-044: while no thread of the pause is known, the state and the status bar say so. When the debugger tells of one during
/// the pause, the statement is shown and marked, and the status bar stops saying it.
#[test]
fn pause_when_its_thread_becomes_known_later_should_show_the_statement_then() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place(SEVENTH);
    let program = shell.debugging.start_running().expect("the program runs");
    program.report("thread", json!({"reason": "exited", "threadId": 1}));

    // Act
    program.report("stopped", json!({"reason": "breakpoint", "allThreadsStopped": true}));
    let reason = shell.wait_for_reason();
    let status = shell.debugging.shell.status_bar();
    program.report("thread", json!({"reason": "started", "threadId": 1}));
    let is_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Assert
    assert!(reason.contains("which thread"), "{reason}");
    assert_eq!(status, reason);
    assert!(is_marked, "the statement is not marked: {}", shell.statement());
    assert_ne!(shell.debugging.shell.status_bar(), reason);
}

/// Covers DEBUGRUN-044 and DEBUGRUN-045: a place that the file does not have is told with the reason and is not marked, though the document is opened.
#[test]
fn pause_when_the_file_has_no_such_line_should_open_it_and_say_why_nothing_is_marked() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place([90, 1, 90, 5]);

    // Act
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();

    // Assert
    assert!(reason.contains("Cart.cs") && reason.contains("90"), "{}", shell.statement());
    let mut expected = shell.told([90, 1, 90, 5], false);
    expected.as_object_mut().expect("the state is an object").insert("reason".to_owned(), json!(reason));
    assert_eq!(shell.statement(), expected);
    assert_eq!(shell.caret().map(|(path, ..)| path), Some(shell.cart));
}

/// Covers DEBUGRUN-044: a file that cannot be opened is told with the reason, and the session goes on.
#[test]
fn pause_when_the_file_cannot_be_opened_should_say_why() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.set_frames(vec![frame_at(Some(Path::new("Cart.cs")), SEVENTH)]);

    // Act
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();
    let outcome = shell.debugging.shell.run(CONTINUE);

    // Assert
    assert!(reason.contains("Cart.cs") && reason.contains("cannot be opened"), "{}", shell.statement());
    assert_eq!((shell.statement().get("isMarked"), shell.caret()), (Some(&json!(false)), None));
    assert!(shell.debugging.wait_for_session("running"), "the program does not run on: {outcome:?}");
}

/// Covers DEBUGRUN-044 and DEBUGRUN-045: a file that cannot be read is opened and has no text to mark, which the state tells with the place and the
/// status bar says.
#[test]
fn pause_when_the_file_cannot_be_read_should_say_that_it_is_not_open_as_text() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    let missing = shell.debugging.shell.path_of("Missing.cs");
    shell.debugging.fake_adapter.set_frames(vec![frame_at(Some(&missing), SEVENTH)]);

    // Act
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();

    // Assert
    assert!(reason.contains("Missing.cs") && reason.contains("not open as text"), "{}", shell.statement());
    let state = shell.statement();
    assert_eq!((state.get("line"), state.get("isMarked")), (Some(&json!(7)), Some(&json!(false))), "{state}");
    assert_eq!(shell.debugging.shell.status_bar(), reason);
}

/// Covers DEBUGRUN-043 and DEBUGRUN-044: the status bar says why nothing is marked only as long as that is true, so the sentence goes when the program
/// runs on.
#[test]
fn continue_when_the_status_bar_says_why_nothing_is_marked_should_take_the_sentence_back() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();
    let said = shell.debugging.shell.status_bar();

    // Act
    let outcome = shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.wait_for(&json!({})) && shell.debugging.wait_for_session("running");

    // Assert
    assert!(!reason.is_empty() && said == reason, "the status bar says {said:?}, the state {reason:?}");
    assert!(has_run_on, "the program does not run on: {outcome:?}");
    assert_ne!(shell.debugging.shell.status_bar(), reason);
}

/// Covers DEBUGRUN-044 and DEBUGRUN-045: a statement that could not be marked gets its mark when its document is opened again and has a text then, and
/// the reason goes from the state and from the status bar.
#[test]
fn document_when_opened_again_with_a_text_should_get_the_mark_and_take_the_reason_back() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    fs::remove_file(&shell.cart).expect("the source file can be taken away");
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();

    // Act
    fs::write(&shell.cart, CART).expect("the source file can be written");
    shell.run_on_cart("window.close-document");
    shell.run_on_cart("file.open-file");
    let is_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Assert
    assert!(reason.contains("not open as text"), "the file was not there at first: {reason:?}");
    assert!(is_marked, "state: {}", shell.statement());
    assert_ne!(shell.debugging.shell.status_bar(), reason);
}

/// Covers DEBUGRUN-044 and DEBUGRUN-045: a document that is closed while the program is paused has no mark, which the state tells without a reason, and
/// it gets the mark again when it is opened again.
#[test]
fn document_when_closed_and_opened_again_while_paused_should_get_the_mark_again() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Act
    shell.run_on_cart("window.close-document");
    let is_unmarked = shell.wait_for(&shell.told(SEVENTH, false));
    shell.run_on_cart("file.open-file");
    let is_marked_again = shell.wait_for(&shell.told(SEVENTH, true));

    // Assert
    assert!(was_marked && is_unmarked && is_marked_again, "state: {}", shell.statement());
}

/// Covers DEBUGRUN-041 as far as it needs no Call Stack: while the newest frame is the current one, the call of the other frame on the stack has the gray fill
/// of THEMEDARK-312 and no arrow, and both marks go when the program runs on (DEBUGRUN-043).
#[test]
fn pause_when_the_stack_has_another_frame_should_fill_its_call_in_gray_without_an_arrow() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    let call_fill: fn(&ThemeColors) -> ThemeColor = |_| ThemeColor::rgb(0x4E, 0x4E, 0x4E);
    let mut caller = frame_at(Some(&shell.cart), EIGHTH);
    caller["id"] = json!(11);
    shell.debugging.fake_adapter.set_frames(vec![frame_at(Some(&shell.cart), SEVENTH), caller]);

    // Act
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let painted_paused = painted_in(&mut window, call_fill);
    let arrows = ["editor-mark-icon-7", "editor-mark-icon-8"].map(|selector| window.debug_bounds(selector).is_some());
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.wait_for(&json!({}));
    let painted_running = painted_in(&mut window, call_fill);

    // Assert
    assert!(was_marked && has_run_on, "state: {}", shell.statement());
    assert_eq!(arrows, [true, false]);
    assert_eq!(painted_paused, painted_running + 1, "the call of the other frame has no gray fill");
}
