//! Integration tests for the marks of the calls that led to where a paused program is (DEBUGRUN-041, DEBUGRUN-043, DEBUGRUN-044), in the shell of the
//! debugging tests with the text editor.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{ScaledPixels, VisualTestContext};
use rustide_commands::CommandArguments;
use rustide_editor_view::register_text_editor;
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::debugging_shell::{CONTINUE, DebuggingShell, STOP_DEBUGGING};

/// The text of each source file of these tests. Its third and fourth line are statements that begin at the fifth column.
const SOURCE: &str = "void Total()\n{\n    var total = Sum(prices);\n    return Rounded(total);\n}\n";

/// Where the statement of the third line is, as the debugger tells it: the lines and columns of its beginning and of its end.
const THIRD: [u32; 4] = [3, 5, 3, 29];

/// Where the statement of the fourth line is.
const FOURTH: [u32; 4] = [4, 5, 4, 27];

/// Where a call inside the statement of the fourth line is.
const INSIDE_FOURTH: [u32; 4] = [4, 12, 4, 26];

/// The debugging shell with the text editor, its main window, and the source files `Cart.cs` and `Order.cs`.
struct CallShell {
    /// The shell.
    debugging: DebuggingShell,
    /// The main window.
    window: VisualTestContext,
    /// The path of `Cart.cs`.
    cart: PathBuf,
    /// The path of `Order.cs`.
    order: PathBuf,
}

impl CallShell {
    /// Sets up the shell.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new() -> Result<Self, String> {
        let mut debugging = DebuggingShell::new()?;
        debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        let [cart, order] = ["Cart.cs", "Order.cs"].map(|name| debugging.shell.path_of(name));
        for path in [&cart, &order] {
            fs::write(path, SOURCE).map_err(|error| error.to_string())?;
        }
        let window = debugging.shell.open_window();
        Ok(Self { debugging, window, cart, order })
    }

    /// Runs the command `id` with `path`.
    fn run_on(&self, id: &'static str, path: &Path) {
        self.debugging.shell.run_with(id, &CommandArguments::default().with("path", path.to_string_lossy()));
        self.debugging.shell.settle();
    }

    /// Starts a session and pauses its program where `frames` say, the newest first. Returns whether the next statement was marked in time.
    ///
    /// # Errors
    ///
    /// Returns that the program did not pause.
    fn pause_at(&self, frames: Vec<Value>) -> Result<bool, String> {
        self.debugging.fake_adapter.set_frames(frames);
        self.debugging.start_paused()?;
        let is_marked = |state: &Value| state.get("isMarked") == Some(&json!(true));
        let has_mark = self.debugging.shell.wait_until_shown(|waiting| is_marked(&waiting.state("debug.next-statement")));
        self.debugging.shell.settle();
        Ok(has_mark)
    }

    /// Returns the upper edges of the gray fills that the window has painted, after drawing what there is to draw.
    fn painted_calls(&mut self) -> Vec<ScaledPixels> {
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
        let gray = to_color(Theme::dark().colors.other_call_fill);
        let quads = self.window.update(|drawn, _| drawn.painted_quads());
        quads.iter().filter(|quad| quad.background.as_solid() == Some(gray)).map(|quad| quad.bounds.origin.y).collect()
    }
}

/// Returns a frame of the call stack as the protocol writes it, at `place` of the file at `path` if there is one.
fn frame_at(path: Option<&Path>, place: [u32; 4]) -> Value {
    let [line, column, end_line, end_column] = place;
    let mut frame = json!({"id": 10, "name": "Shop.Total()", "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "moduleId": "m"});
    if let (Some(file), Some(fields)) = (path, frame.as_object_mut()) {
        fields.insert("source".to_owned(), json!({"name": "Source.cs", "path": file.to_string_lossy()}));
    }
    frame
}

/// Covers DEBUGRUN-041 and DEBUGRUN-043: every open document with a call has its mark, not only the one of the next statement, and the marks go from it too
/// when the session ends.
#[test]
fn pause_when_another_open_document_has_a_call_should_mark_it_there_until_the_session_ends() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    shell.run_on("file.open-file", &shell.order);
    let painted_before = shell.painted_calls().len();

    // Act
    let is_marked = shell.pause_at(vec![frame_at(Some(&shell.cart), THIRD), frame_at(Some(&shell.order), FOURTH)]).expect("the program pauses");
    let painted_in_cart = shell.painted_calls().len();
    shell.run_on("file.open-file", &shell.order);
    let painted_in_order = shell.painted_calls().len();
    shell.debugging.shell.run(STOP_DEBUGGING);
    let has_ended = shell.debugging.wait_for_session("stopped");
    let painted_after = shell.painted_calls().len();

    // Assert
    assert!(is_marked && has_ended, "session: {}", shell.debugging.session());
    assert_eq!((painted_in_cart, painted_in_order, painted_after), (painted_before, painted_before + 1, painted_before));
}

/// Covers DEBUGRUN-041 and DEBUGRUN-044: the document of a call is not opened for it. Whenever the user opens it during the pause it gets the mark, and so it
/// does when it is closed and opened again.
#[test]
fn document_when_opened_while_the_program_is_paused_should_get_the_marks_of_its_calls() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let is_marked = shell.pause_at(vec![frame_at(Some(&shell.cart), THIRD), frame_at(Some(&shell.order), FOURTH)]).expect("the program pauses");
    let open = shell.debugging.shell.state("shell.documents").to_string();
    let painted_before = shell.painted_calls().len();

    // Act
    shell.run_on("file.open-file", &shell.order);
    let painted_opened = shell.painted_calls().len();
    shell.run_on("window.close-document", &shell.order);
    let painted_closed = shell.painted_calls().len();
    shell.run_on("file.open-file", &shell.order);
    let painted_again = shell.painted_calls().len();

    // Assert
    assert!(is_marked && !open.contains("Order.cs"), "open documents: {open}");
    assert_eq!((painted_opened, painted_closed, painted_again), (painted_before + 1, painted_before, painted_before + 1));
}

/// Covers DEBUGRUN-041 with DEBUGRUN-056: a method that calls itself without end has as many frames as the debugger lists, and one mark. Calls that overlap
/// have one together.
#[test]
fn pause_when_many_frames_are_at_the_same_place_should_mark_it_once() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let mut frames = vec![frame_at(Some(&shell.cart), THIRD)];
    frames.extend((0..999).map(|_| frame_at(Some(&shell.cart), FOURTH)));
    frames.push(frame_at(Some(&shell.cart), INSIDE_FOURTH));
    let painted_before = shell.painted_calls().len();

    // Act
    let is_marked = shell.pause_at(frames).expect("the program pauses");

    // Assert
    assert!(is_marked, "session: {}", shell.debugging.session());
    assert_eq!(shell.painted_calls().len(), painted_before + 1);
}

/// Covers DEBUGRUN-041 with DEBUGRUN-035 and DEBUGRUN-044: the mark moves with the text when the user inserts a line above it, and goes when the program runs
/// on (DEBUGRUN-043).
#[test]
fn insert_text_when_a_line_is_inserted_above_a_call_should_move_its_mark_with_the_text() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let is_marked = shell.pause_at(vec![frame_at(Some(&shell.cart), THIRD), frame_at(Some(&shell.cart), FOURTH)]).expect("the program pauses");
    let painted_before = shell.painted_calls();

    // Act
    shell.debugging.shell.run("editor.caret-document-start");
    let inserting = shell.debugging.shell.run_with("editor.insert-text", &CommandArguments::default().with("text", "\n"));
    let painted_after = shell.painted_calls();
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.debugging.wait_for_session("running");
    let painted_running = shell.painted_calls().len();

    // Assert
    assert!(is_marked && has_run_on, "session: {}", shell.debugging.session());
    assert_eq!(painted_before.len(), painted_after.len(), "inserting: {inserting:?}");
    assert!(painted_before.last() < painted_after.last(), "the mark stays where it was: {painted_before:?}, {painted_after:?}, inserting: {inserting:?}");
    assert_eq!(painted_running + 1, painted_after.len());
}

/// Covers DEBUGRUN-041: when the newest frame has no source file, such as after Break All in code of the framework, the calls that led there are marked all the
/// same.
#[test]
fn pause_when_the_newest_frame_has_no_source_should_mark_the_other_calls() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    shell.run_on("file.open-file", &shell.cart);
    let painted_before = shell.painted_calls().len();

    // Act
    shell.debugging.fake_adapter.set_frames(vec![frame_at(None, [0, 0, 0, 0]), frame_at(Some(&shell.cart), FOURTH)]);
    shell.debugging.start_paused().expect("the program pauses");
    let has_reason = shell.debugging.shell.wait_until_shown(|waiting| waiting.state("debug.next-statement").get("reason").is_some());
    let painted_paused = shell.painted_calls().len();

    // Assert
    assert!(has_reason, "the next statement: {}", shell.debugging.shell.state("debug.next-statement"));
    assert_eq!(painted_paused, painted_before + 1);
}
