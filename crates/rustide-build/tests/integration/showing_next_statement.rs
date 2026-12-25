//! Integration tests for the command Show Next Statement (DEBUGRUN-046) and the tooltip of the arrow (DEBUGRUN-047).

use std::{fs, path::Path, time::Duration};

use gpui::Modifiers;
use rustide_commands::{CommandArguments, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    debugging_shell::{DebuggingShell, STOP_DEBUGGING, told_by},
    next_statement::{SEVENTH, StatementShell, frame_at},
};

/// The command.
const SHOW_NEXT_STATEMENT: &str = "debug.show-next-statement";

/// Sets up a session that is paused at the seventh line of `Cart.cs`, which has the mark.
///
/// # Errors
///
/// Returns what did not happen.
fn paused_at_seventh() -> Result<StatementShell, String> {
    let shell = StatementShell::new()?;
    shell.set_place(SEVENTH);
    shell.debugging.start_paused()?;
    if shell.wait_for(&shell.told(SEVENTH, true)) { Ok(shell) } else { Err(format!("the statement is not marked: {}", shell.statement())) }
}

/// Covers DEBUGRUN-046: with another document in front and the caret elsewhere, the command brings the document of the statement to the front with the caret
/// where the statement begins.
#[test]
fn show_next_statement_when_another_document_is_in_front_should_bring_the_statement_to_the_front() {
    // Arrange
    let shell = paused_at_seventh().expect("the program is paused");
    shell.debugging.shell.run("editor.caret-document-start");
    let other = shell.debugging.shell.path_of("Other.cs");
    fs::write(&other, "class Other;\n").expect("the other file can be written");
    shell.debugging.shell.run_with("file.open-file", &CommandArguments::default().with("path", other.to_string_lossy()));
    shell.debugging.shell.settle();
    let in_front_before = shell.caret().map(|(path, ..)| path);

    // Act
    let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);
    let is_shown = shell.debugging.shell.wait_until_shown(|_| shell.caret() == Some((shell.cart.clone(), 6, 8)));

    // Assert
    assert_eq!((in_front_before, outcome), (Some(other), CommandOutcome::Completed));
    assert!(is_shown, "the caret is at {:?}", shell.caret());
}

/// Covers DEBUGRUN-046: a document that the user has closed is opened again, with the caret at the statement and the mark.
#[test]
fn show_next_statement_when_the_document_is_closed_should_open_it_again_with_the_mark() {
    // Arrange
    let shell = paused_at_seventh().expect("the program is paused");
    shell.run_on_cart("window.close-document");
    let was_closed = shell.wait_for(&shell.told(SEVENTH, false)) && shell.caret().is_none();

    // Act
    let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);
    let is_marked = shell.wait_for(&shell.told(SEVENTH, true));

    // Assert
    assert!(was_closed && is_marked, "state: {}", shell.statement());
    assert_eq!((outcome, shell.caret()), (CommandOutcome::Completed, Some((shell.cart, 6, 8))));
}

/// Covers DEBUGRUN-046 and DEBUGRUN-044: after an edit above it the statement is where its mark is, and the command goes there.
#[test]
fn show_next_statement_when_the_text_was_edited_should_go_to_the_mark() {
    // Arrange
    let shell = paused_at_seventh().expect("the program is paused");
    shell.debugging.shell.run("editor.caret-document-start");
    shell.debugging.shell.run_with("editor.insert-text", &CommandArguments::default().with("text", "\n\n"));

    // Act
    let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);
    shell.debugging.shell.settle();

    // Assert
    assert_eq!((outcome, shell.caret()), (CommandOutcome::Completed, Some((shell.cart, 8, 8))));
}

/// Covers DEBUGRUN-046: a statement that is scrolled out of view comes into view, which its arrow in the margin shows.
#[test]
fn show_next_statement_when_the_statement_is_out_of_view_should_scroll_to_it() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    fs::write(&shell.cart, "class Cart;\n".repeat(900)).expect("the source file can be written");
    shell.set_place([500, 1, 500, 12]);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told([500, 1, 500, 12], true));
    shell.debugging.shell.run("editor.caret-document-start");
    window.run_until_parked();
    let is_in_view_before = window.debug_bounds("editor-mark-icon-500").is_some();

    // Act
    let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);
    window.run_until_parked();

    // Assert
    assert!(was_marked && !is_in_view_before, "state: {}", shell.statement());
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(window.debug_bounds("editor-mark-icon-500").is_some(), "the statement is not in view");
}

/// Covers DEBUGRUN-046 and DEBUGRUN-075: without a paused program the command is dimmed, fails, and says how far the session is.
#[test]
fn show_next_statement_when_the_program_is_not_paused_should_fail_with_the_state() {
    for state in ["stopped", "starting", "running"] {
        // Arrange
        let (debugging, _program) = if state == "stopped" {
            (DebuggingShell::new().expect("the shell can be set up"), None)
        } else {
            DebuggingShell::in_state(state).expect("the session gets into the state")
        };

        // Act
        let is_enabled = debugging.shell.is_enabled(SHOW_NEXT_STATEMENT);
        let outcome = debugging.shell.run(SHOW_NEXT_STATEMENT);

        // Assert
        assert!(!is_enabled, "{state}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(state)), "{state}: {outcome:?}");
    }
}

/// Covers DEBUGRUN-046 and DEBUGRUN-044: when the debugger told no place, or one in a file that cannot be opened, the command fails with the reason that the
/// state tells, and opens nothing.
#[test]
fn show_next_statement_when_no_place_can_be_shown_should_fail_with_the_reason() {
    for (case, path) in [("no source file", None), ("a path that is not a whole one", Some(Path::new("Cart.cs")))] {
        // Arrange
        let shell = StatementShell::new().expect("the shell can be set up");
        shell.debugging.fake_adapter.set_frames(vec![frame_at(path, SEVENTH)]);
        shell.debugging.start_paused().expect("the program pauses");
        let reason = shell.wait_for_reason();

        // Act
        let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);

        // Assert
        assert!(!reason.is_empty(), "case: {case}: {}", shell.statement());
        assert_eq!(outcome, CommandOutcome::Failed { message: reason }, "case: {case}");
        assert_eq!(shell.caret(), None, "case: {case}");
    }
}

/// Covers DEBUGRUN-046 with DEBUGRUN-081: an agent needs no permission to show the statement of a file that it may use. One that is closed to it stays closed:
/// the command fails, the state stays as it was, and a person opens the file with the same command.
#[test]
fn show_next_statement_when_an_agent_runs_it_should_open_only_files_that_it_may_use() {
    // Arrange
    let ordinary = paused_at_seventh().expect("the program is paused");
    ordinary.run_on_cart("window.close-document");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let secret = elsewhere.path().join("Vault.cs");
    fs::write(&secret, "class Vault;\n").expect("the file can be written");
    let closed = StatementShell::new().expect("the shell can be set up");
    closed.debugging.fake_adapter.set_frames(vec![frame_at(Some(&secret), [1, 1, 1, 13])]);
    closed.debugging.start_paused().expect("the program pauses");
    let is_open = |state: Value| state.get("isMarked") == Some(&json!(true));
    let was_shown = closed.debugging.shell.wait_until_shown(|_| is_open(closed.statement()));
    closed.debugging.shell.run_with("window.close-document", &CommandArguments::default().with("path", secret.to_string_lossy()));
    closed.debugging.shell.settle();
    let before = closed.statement();

    // Act
    let allowed = ordinary.debugging.run_as_agent(SHOW_NEXT_STATEMENT);
    let is_marked = ordinary.wait_for(&ordinary.told(SEVENTH, true));
    let refused = closed.debugging.run_as_agent(SHOW_NEXT_STATEMENT);
    closed.debugging.shell.settle();
    let after_the_agent = (closed.statement(), closed.caret());
    let by_the_user = closed.debugging.shell.run(SHOW_NEXT_STATEMENT);
    let is_shown_again = closed.debugging.shell.wait_until_shown(|_| is_open(closed.statement()));

    // Assert
    assert!(was_shown && is_marked, "{before}, {}", ordinary.statement());
    assert_eq!(allowed, CommandOutcome::Completed);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{}", told_by(&refused));
    assert_eq!(after_the_agent, (before, None));
    assert_eq!((by_the_user, is_shown_again), (CommandOutcome::Completed, true));
}

/// Covers DEBUGRUN-046: an agent is refused a statement outside its folders also while the file is open, and the caret of the user stays where it is.
#[test]
fn show_next_statement_when_an_agent_runs_it_for_an_open_file_outside_its_folders_should_change_nothing() {
    // Arrange
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let secret = elsewhere.path().join("Vault.cs");
    fs::write(&secret, "class Vault;\nclass Lock;\n").expect("the file can be written");
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.set_frames(vec![frame_at(Some(&secret), [2, 1, 2, 12])]);
    shell.debugging.start_paused().expect("the program pauses");
    let was_shown = shell.debugging.shell.wait_until_shown(|_| shell.statement().get("isMarked") == Some(&json!(true)));
    shell.debugging.shell.run("editor.caret-document-start");
    let before = (shell.statement(), shell.caret());

    // Act
    let refused = shell.debugging.run_as_agent(SHOW_NEXT_STATEMENT);
    shell.debugging.shell.settle();

    // Assert
    assert!(was_shown && before.1.is_some(), "{before:?}");
    assert!(told_by(&refused).contains("outside the folders"), "{}", told_by(&refused));
    assert_eq!((shell.statement(), shell.caret()), before);
}

/// Returns the state `state` as an agent without a permission reads it.
fn read_as_agent(shell: &StatementShell, state: &str) -> Value {
    let read = |app: &mut gpui::App| StateRegistry::read(app, state).unwrap_or_default();
    shell.debugging.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read))
}

/// Covers DEBUGRUN-117 with DEBUGRUN-046: a person runs the command and it fails with a reason that names the file, whose path is that of no ordinary file and
/// so lies outside for an agent. The status bar tells the person, and an agent the text that stood there before.
#[test]
fn show_next_statement_when_it_fails_for_a_person_should_not_name_the_file_to_an_agent() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.set_frames(vec![frame_at(Some(Path::new("Vault.cs")), SEVENTH)]);
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();
    shell.debugging.shell.context.update(|app| StatusMessage::set(app, "said before"));

    // Act
    let outcome = shell.debugging.shell.run(SHOW_NEXT_STATEMENT);

    // Assert
    assert!(reason.contains("Vault.cs"), "{reason}");
    assert_eq!((outcome, shell.debugging.shell.status_bar()), (CommandOutcome::Failed { message: reason.clone() }, reason));
    assert_eq!(read_as_agent(&shell, "shell.status-bar").get("text"), Some(&json!("said before")));
}

/// Covers DEBUGRUN-117 with DEBUGRUN-044 and DEBUGRUN-046: the debugger tells no line of a newest frame outside the folders of an agent. The reason names the
/// file, so the agent is not told it, neither by the state, nor by the status bar, nor by the command, which says only that the place lies outside.
#[test]
fn next_statement_when_a_frame_outside_has_no_line_should_not_tell_an_agent_the_reason() {
    // Arrange
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let secret = elsewhere.path().join("Vault.cs");
    fs::write(&secret, "class Vault;\n").expect("the file can be written");
    let shell = StatementShell::new().expect("the shell can be set up");
    let frame = frame_at(Some(&secret), [0, 0, 0, 0]);
    let name = frame["source"]["name"].as_str().unwrap_or_default().to_owned();
    shell.debugging.fake_adapter.set_frames(vec![frame]);
    shell.debugging.start_paused().expect("the program pauses");
    let reason = shell.wait_for_reason();

    // Act
    let refused = shell.debugging.run_as_agent(SHOW_NEXT_STATEMENT);
    let read = ["debug.next-statement", "shell.status-bar"].map(|state| read_as_agent(&shell, state));

    // Assert
    assert!(!name.is_empty() && reason.contains(&name), "{reason}");
    assert!(told_by(&refused).contains("outside the folders"), "{}", told_by(&refused));
    assert_eq!(read[0], json!({}));
    assert!(!read[1].to_string().contains(&name), "{}", read[1]);
}

/// Covers DEBUGRUN-047: the pointer over the arrow shows a tooltip, which is gone with the arrow when the session has ended.
#[test]
fn arrow_when_the_pointer_rests_on_it_should_show_a_tooltip() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    window.run_until_parked();
    let arrow = window.debug_bounds("editor-mark-icon-7").expect("the arrow is drawn");

    // Act
    window.simulate_mouse_move(arrow.center(), None, Modifiers::default());
    window.executor().advance_clock(Duration::from_secs(2));
    window.run_until_parked();
    let is_told = window.debug_bounds("tooltip").is_some();
    shell.debugging.shell.run(STOP_DEBUGGING);
    let has_ended = shell.wait_for(&json!({}));
    window.run_until_parked();

    // Assert
    assert!(was_marked && has_ended, "state: {}", shell.statement());
    assert!(is_told, "no tooltip shows over the arrow at {arrow:?}");
    assert!(window.debug_bounds("editor-mark-icon-7").is_none());
}
