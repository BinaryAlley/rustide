//! Integration tests for what the mouse does with the texts of a run in the Test Explorer: the numbers of warnings and errors (TESTEXP-004) and the texts of
//! the details (TESTEXP-050).

use gpui::{Modifiers, MouseButton, point, px};
use rustide_test_explorer::TestState;
use rustide_user_interface::OutputService;
use serde_json::json;

use crate::{
    running_tests::shell_with_found_tests,
    test_explorer_shell::{bounds_of, report_of},
};

/// Covers TESTEXP-004: a click on the numbers of warnings and errors, at the right end of the status line, leads to the output of the tests. This fails: the
/// numbers are plain text that a click does nothing with.
#[test]
fn click_when_the_numbers_of_warnings_and_errors_are_clicked_should_choose_the_output_of_the_tests() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();
    let mut window = shell.open_window();
    shell.context.update(|app| OutputService::register(app, "Build").map(drop)).expect("nothing else has the name");
    let is_other_chosen = shell.context.update(|app| OutputService::choose(app, "Build"));
    let line = bounds_of(&mut window, "test-explorer-status-line");

    // Act
    window.simulate_click(point(line.right() - px(20.0), line.center().y), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(is_other_chosen);
    assert_eq!(shell.window_state("statusCounts"), json!(["0 Warnings", "0 Errors"]));
    assert_eq!(shell.state("output.text").get("selected"), Some(&json!("Tests")));
}

/// Covers TESTEXP-050: a text in the details can be selected with the mouse and copied. This fails: a drag over the details selects nothing.
#[test]
fn copy_when_the_details_were_dragged_over_should_put_their_text_on_the_clipboard() {
    // Arrange
    let (mut shell, tests) = shell_with_found_tests();
    let mut window = shell.open_window();
    shell.report(vec![report_of(&tests, "Starts_at_zero", TestState::Failed, 1_000, Some("Expected 0, but was 7."))]);
    shell.select("Starts_at_zero", "only");
    window.run_until_parked();
    let source = bounds_of(&mut window, "test-explorer-details-source");
    let start = point(source.left(), source.top() - px(4.0));

    // Act
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(400.0), px(300.0)), Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_up(start + point(px(400.0), px(300.0)), MouseButton::Left, Modifiers::none());
    window.simulate_keystrokes("ctrl-c");
    window.run_until_parked();

    // Assert
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert!(copied.contains("Expected 0, but was 7."), "{copied:?}");
}
