//! Integration tests for selecting and copying the text of the details (TESTEXP-050): with the commands, from the Edit menu and with the mouse.

use gpui::{Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_test_explorer::TestState;
use rustide_user_interface::EditTarget;
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, click, report_of, sample_tests, text_in};

/// The command that copies what is selected of the details.
const COPY_DETAILS: &str = "test.copy-details";

/// The command that selects all text of the details.
const SELECT_ALL_DETAILS: &str = "test.select-all-details";

/// The link to the source of the test.
const SOURCE_LINK: &str = "test-explorer-details-source";

/// The message of the failed test.
const MESSAGE: &str = "Expected 0, but was 7.\n  at the end";

/// Returns the shell with the sample tests, of which `Starts_at_zero` failed with [`MESSAGE`] and is selected.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_failed_test() -> TestExplorerShell {
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(vec![report_of(&tests, "Starts_at_zero", TestState::Failed, 300_000, Some(MESSAGE))]);
    shell.select("Starts_at_zero", "only");
    shell
}

/// Returns what the state says is selected of the text of the details.
fn selected_text(shell: &TestExplorerShell) -> Value {
    shell.window_state("details").get("selectedText").cloned().unwrap_or_else(|| json!("the state has no such field"))
}

/// Returns the text on the clipboard.
fn copied(shell: &TestExplorerShell) -> Option<String> {
    shell.context.read_from_clipboard().and_then(|item| item.text())
}

/// Drags the mouse from `start` to `end` with the left button.
fn drag(window: &mut VisualTestContext, start: Point<Pixels>, end: Point<Pixels>) {
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Covers TESTEXP-050: the commands select all text of the details and copy it, line by line as it is shown, also while the window is not drawn.
#[test]
fn copy_details_when_all_text_was_selected_should_copy_what_the_state_says_is_selected() {
    // Arrange
    let shell = shell_with_failed_test();
    let before = selected_text(&shell);

    // Act
    let outcomes = (shell.run(SELECT_ALL_DETAILS, &[]), shell.run(COPY_DETAILS, &[]));

    // Assert
    let expected = format!(
        "Test Detail Summary\nShop.Tests.Orders.ScoreTests.Starts_at_zero\nSource: ScoreTests.cs line 40\nDuration: {}\nMessage:\n{MESSAGE}",
        text_in(&shell.window_state("details"), "duration")
    );
    assert_eq!(before, Value::Null);
    assert_eq!(outcomes, (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(selected_text(&shell), json!(expected));
    assert_eq!(copied(&shell), Some(expected));
}

/// Covers TESTEXP-050: with nothing selected, or no details to select from, the commands fail and the clipboard stays as it is.
#[test]
fn copy_details_when_nothing_is_selected_should_fail_and_leave_the_clipboard_alone() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let outcomes = [SELECT_ALL_DETAILS, COPY_DETAILS].map(|command| shell.run(command, &[]));

    // Assert
    for outcome in outcomes {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.ends_with('.')), "{outcome:?}");
    }
    assert_eq!(copied(&shell), None);
}

/// Covers TESTEXP-050: what was selected of one row's details is not selected any more when others are shown, nor when the first are shown again.
#[test]
fn window_state_when_other_details_are_shown_should_have_no_text_selected() {
    // Arrange
    let shell = shell_with_failed_test();
    shell.run(SELECT_ALL_DETAILS, &[]);
    let selected = selected_text(&shell);

    // Act
    shell.select("Adds_the_price", "only");
    let of_the_other = selected_text(&shell);
    shell.select("Starts_at_zero", "only");
    let of_the_first = selected_text(&shell);

    // Assert
    assert!(selected.as_str().is_some_and(|text| text.contains(MESSAGE)), "{selected}");
    assert_eq!((of_the_other, of_the_first), (Value::Null, Value::Null));
}

/// Covers TESTEXP-050: the rows Select All and Copy of the Edit menu act on the details while the window is in use.
#[test]
fn edit_commands_when_the_window_is_in_use_should_act_on_the_details() {
    // Arrange
    let mut shell = shell_with_failed_test();
    let _window = shell.open_window();

    // Act
    let outcomes = shell.context.update(|app| {
        let Some(EditTarget::ToolWindow(commands)) = EditTarget::current(app) else { return None };
        Some(["edit.select-all", "edit.copy"].map(|id| commands.run(CommandId::new(id), app)))
    });

    // Assert
    assert_eq!(outcomes, Some([Ok(()), Ok(())]));
    assert!(copied(&shell).is_some_and(|text| text.contains(MESSAGE)), "{:?}", copied(&shell));
}

/// Covers TESTEXP-050: the mouse selects from where it was pressed to where it is, whichever way it went, and a press alone selects nothing.
#[test]
fn drag_when_it_goes_up_or_down_should_select_the_same_text() {
    // Arrange
    let mut shell = shell_with_failed_test();
    let mut window = shell.open_window();
    let link = bounds_of(&mut window, SOURCE_LINK);
    let (upper, lower) = (point(link.left() + px(1.0), link.center().y), point(link.right() + px(300.0), link.center().y + link.size.height));

    // Act
    drag(&mut window, upper, lower);
    let downwards = selected_text(&shell);
    drag(&mut window, lower, lower);
    let pressed = selected_text(&shell);
    drag(&mut window, lower, upper);
    let upwards = selected_text(&shell);

    // Assert
    assert_eq!(downwards, json!(format!("ScoreTests.cs line 40\nDuration: {}", text_in(&shell.window_state("details"), "duration"))));
    assert_eq!((pressed, upwards), (Value::Null, downwards));
}

/// Covers TESTEXP-050 and TESTEXP-051: a drag that begins and ends on a link selects its text and opens nothing; a click on it still opens the source.
#[test]
fn drag_when_it_stays_on_a_link_should_select_and_open_nothing() {
    // Arrange
    let mut shell = shell_with_failed_test();
    let mut window = shell.open_window();
    let link = bounds_of(&mut window, SOURCE_LINK);

    // Act
    drag(&mut window, point(link.left() + px(1.0), link.center().y), point(link.right() - px(1.0), link.center().y));
    let (selected, opened_by_drag) = (selected_text(&shell), shell.active_document());
    click(&mut window, SOURCE_LINK);
    let opened_by_click = shell.active_document();

    // Assert
    assert_eq!(selected, json!("ScoreTests.cs"));
    assert_eq!(opened_by_drag, None);
    assert_eq!(opened_by_click.map(|(_, line)| line), Some(39));
}
