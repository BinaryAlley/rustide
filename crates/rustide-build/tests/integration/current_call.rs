//! Integration tests for showing the call of another current frame than the newest one (DEBUGRUN-041, DEBUGRUN-081, DEBUGRUN-112), in the shell of the tests of
//! the next statement.

use std::{cell::RefCell, fs, path::PathBuf};

use gpui::{App, VisualTestContext};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugServiceError, HIGHLIGHT_STATEMENTS, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    debugging_shell::{CONTINUE, STOP_DEBUGGING},
    next_statement::{SEVENTH, StatementShell, frame_at, painted_in},
};

/// The text of the file with the call. Its third line is a statement that begins at the fifth column.
const ORDER: &str = "void Pay()\n{\n    cart.Total();\n}\n";

/// Where the statement of the third line is, as the debugger tells it.
const THIRD: [u32; 4] = [3, 5, 3, 18];

/// The fill of the call of the current frame.
const CALL_FILL: fn(&ThemeColors) -> ThemeColor = |colors| colors.current_call_fill;

/// The shell with a program that is paused in `Cart.cs`, where `Order.cs` has called it, and with the main window.
struct CallShell {
    /// The shell.
    statements: StatementShell,
    /// The main window.
    window: VisualTestContext,
    /// The path of `Order.cs`, which no document shows.
    order: PathBuf,
}

impl CallShell {
    /// Sets up the shell with `Order.cs` in the folder of the solution.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new() -> Result<Self, String> {
        let statements = StatementShell::new()?;
        let order = statements.debugging.shell.path_of("Order.cs");
        fs::write(&order, ORDER).map_err(|error| error.to_string())?;
        Self::with_call_in(statements, order)
    }

    /// Pauses the program of `statements` with a call in the file at `order`.
    ///
    /// # Errors
    ///
    /// Returns that the program does not pause.
    fn with_call_in(mut statements: StatementShell, order: PathBuf) -> Result<Self, String> {
        let window = statements.debugging.shell.open_window();
        statements.debugging.fake_adapter.set_frames(vec![frame_at(Some(&statements.cart), SEVENTH), frame_at(Some(&order), THIRD)]);
        statements.debugging.start_paused()?;
        if !statements.wait_for(&statements.told(SEVENTH, true)) {
            return Err(format!("the next statement is not marked: {}", statements.statement()));
        }
        Ok(Self { statements, window, order })
    }

    /// Makes the call at `index` the current one for `origin`, and lets what follows settle.
    fn choose_for(&self, origin: CommandOrigin, index: usize) -> Result<(), DebugServiceError> {
        let shell = &self.statements.debugging.shell;
        let choose = |app: &mut App| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context));
        let chosen = shell.context.update(|app| CommandDispatcher::run_for(app, origin, choose));
        shell.settle();
        chosen
    }

    /// Waits until `count` pieces of the call of the current frame are painted, and returns whether that happened in time.
    fn wait_for_marks(&mut self, count: usize) -> bool {
        let mut window = self.window.clone();
        let painted = RefCell::new(&mut window);
        self.statements.debugging.shell.wait_until_shown(|_| painted_in(&mut painted.borrow_mut(), CALL_FILL) == count)
    }

    /// Runs the command `id` with the path of `Order.cs`.
    fn run_on_order(&self, id: &'static str) {
        let arguments = CommandArguments::default().with("path", self.order.to_string_lossy());
        self.statements.debugging.shell.run_with(id, &arguments);
        self.statements.debugging.shell.settle();
    }

    /// Returns whether a document of `Order.cs` is open.
    fn is_order_open(&self) -> bool {
        let documents = self.statements.debugging.shell.state("shell.documents");
        let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.iter().any(|document| document.get("path") == Some(&json!(self.order.to_string_lossy())))
    }
}

/// Covers FILECMD-049 for the mark: a document that is saved to another file is not about the call any more, so the mark goes.
#[test]
fn save_as_when_the_document_has_the_mark_of_the_call_should_take_it_away() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let chosen = shell.choose_for(CommandOrigin::User, 1);
    let was_marked = shell.wait_for_marks(1);
    let copy = shell.order.with_file_name("Copy.cs");

    // Act
    shell.statements.debugging.shell.run_with("file.save-as", &CommandArguments::default().with("path", copy.to_string_lossy()));
    let is_unmarked = shell.wait_for_marks(0);

    // Assert
    assert_eq!((chosen, was_marked, is_unmarked), (Ok(()), true, true));
    assert_eq!(shell.statements.caret().map(|(path, ..)| path), Some(copy));
}

/// Covers DEBUGRUN-041, DEBUGRUN-112 and DEBUGRUN-043: the call of a chosen frame is shown with the caret at it and marked, choosing it again shows it again,
/// and the newest frame brings the next statement back and takes the mark away.
#[test]
fn choose_frame_when_a_call_is_chosen_should_show_and_mark_it_until_the_newest_one_is() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let is_unmarked = shell.wait_for_marks(0);

    // Act
    let chosen = shell.choose_for(CommandOrigin::User, 1);
    let is_marked = shell.wait_for_marks(1);
    let at_call = shell.statements.caret();
    shell.statements.run_on_cart("file.open-file");
    let elsewhere = shell.statements.caret().map(|(path, ..)| path);
    let again = shell.choose_for(CommandOrigin::User, 1);
    let is_shown_again = shell.wait_for_marks(1);
    let at_call_again = shell.statements.caret();
    let newest = shell.choose_for(CommandOrigin::User, 0);
    let is_gone = shell.wait_for_marks(0);

    // Assert
    assert_eq!((is_unmarked, chosen, is_marked), (true, Ok(()), true));
    assert_eq!(at_call, Some((shell.order.clone(), 2, 4)));
    assert_eq!((elsewhere.as_ref(), again, is_shown_again), (Some(&shell.statements.cart), Ok(()), true));
    assert_eq!(at_call_again, at_call);
    assert_eq!((newest, is_gone), (Ok(()), true));
    assert_eq!(shell.statements.caret(), Some((shell.statements.cart.clone(), 6, 8)));
}

/// Covers DEBUGRUN-041 with OPTDEBUG-026: the mark comes again with the document that is closed and opened, and stays while statements are not highlighted.
#[test]
fn document_when_closed_and_opened_again_should_get_the_mark_of_the_current_call_again() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let chosen = shell.choose_for(CommandOrigin::User, 1);
    let is_marked = shell.wait_for_marks(1);

    // Act
    shell.run_on_order("window.close-document");
    let is_closed = shell.wait_for_marks(0) && !shell.is_order_open();
    shell.run_on_order("file.open-file");
    let is_marked_again = shell.wait_for_marks(1);
    shell.statements.debugging.shell.context.update(|app| SettingsRegistry::set(app, &HIGHLIGHT_STATEMENTS, false));
    let stays = shell.wait_for_marks(1);

    // Assert
    assert_eq!((chosen, is_marked, is_closed, is_marked_again, stays), (Ok(()), true, true, true, true));
}

/// Covers DEBUGRUN-043 and DEBUGRUN-112: the mark goes when the program runs on and when the session ends.
#[test]
fn session_when_the_program_goes_on_or_ends_should_take_the_mark_of_the_current_call_away() {
    for command in [CONTINUE, STOP_DEBUGGING] {
        // Arrange
        let mut shell = CallShell::new().expect("the shell can be set up");
        let chosen = shell.choose_for(CommandOrigin::User, 1);
        let is_marked = shell.wait_for_marks(1);

        // Act
        shell.statements.debugging.shell.run(command);
        let is_gone = shell.wait_for_marks(0);

        // Assert
        assert_eq!((chosen, is_marked, is_gone), (Ok(()), true, true), "{command}");
        assert!(shell.is_order_open(), "{command}: the document stays open");
    }
}

/// Covers DEBUGRUN-041 and DEBUGRUN-081: a file that is no ordinary one, or that is closed to the agent who chose the frame, is not opened, and the status bar
/// says so until the program runs on. The same file is opened for a person.
#[test]
fn choose_frame_when_the_file_may_not_be_opened_should_say_so_in_the_status_bar() {
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let closed = elsewhere.path().join("Order.cs");
    fs::write(&closed, ORDER).expect("the file can be written");
    let agent = CommandOrigin::Agent(None);
    for (path, origin, is_opened) in
        [(PathBuf::from("Order.cs"), CommandOrigin::User, false), (closed.clone(), agent, false), (closed, CommandOrigin::User, true)]
    {
        // Arrange
        let statements = StatementShell::new().expect("the shell can be set up");
        let mut shell = CallShell::with_call_in(statements, path.clone()).expect("the program pauses");

        // Act
        let chosen = shell.choose_for(origin, 1);
        let is_marked = shell.wait_for_marks(usize::from(is_opened));
        let said = shell.statements.debugging.shell.status_bar();
        shell.statements.debugging.shell.run(CONTINUE);
        let runs_on = shell.statements.debugging.wait_for_session("running");

        // Assert
        assert_eq!((chosen, is_marked, runs_on), (Ok(()), true, true), "{path:?}, {origin:?}");
        assert_eq!(shell.is_order_open(), is_opened, "{path:?}, {origin:?}");
        assert_eq!(said.contains("Order.cs, which cannot be opened"), !is_opened, "{path:?}, {origin:?}: {said}");
        assert!(!shell.statements.debugging.shell.status_bar().contains("cannot be opened"), "{path:?}, {origin:?}");
    }
}

/// Covers DEBUGRUN-041: a call in a line that the file does not have is not marked, and the status bar says so.
#[test]
fn choose_frame_when_the_file_has_no_such_line_should_say_so() {
    // Arrange
    let shell = CallShell::new().expect("the shell can be set up");
    fs::write(&shell.order, "void Pay()").expect("the file can be written");

    // Act
    let chosen = shell.choose_for(CommandOrigin::User, 1);
    let is_told = shell.statements.debugging.shell.wait_until_shown(|waiting| waiting.status_bar().contains("no such line"));

    // Assert
    assert_eq!((chosen, is_told), (Ok(()), true), "{}", shell.statements.debugging.shell.status_bar());
}

/// Covers DEBUGRUN-112 with AGENTS.md rule 25: a call that is left before its file was looked at is not shown any more.
#[test]
fn choose_frame_when_another_is_chosen_at_once_should_show_only_the_last_one() {
    // Arrange
    let mut shell = CallShell::new().expect("the shell can be set up");
    let context = shell.statements.debugging.shell.context.clone();

    // Act
    let chosen = context.update(|app| {
        let service = DebugService::global(app);
        [1, 0].map(|index| service.update(app, |chosen_by, service_context| chosen_by.choose_frame(index, service_context)))
    });
    shell.statements.debugging.shell.settle();
    let is_unmarked = shell.wait_for_marks(0);

    // Assert
    assert_eq!((chosen, is_unmarked), ([Ok(()), Ok(())], true));
    assert!(!shell.is_order_open());
    assert_eq!(shell.statements.statement(), shell.statements.told(SEVENTH, true));
}
