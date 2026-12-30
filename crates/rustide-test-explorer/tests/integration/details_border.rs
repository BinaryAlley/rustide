//! Integration tests for the border between the Test Explorer's list and its details, which can be dragged (TESTEXP-006).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_test_explorer::TestState;
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, press, report_of, sample_tests};

/// The border.
const BORDER: &str = "test-explorer-details-border";

/// The command that moves it.
const MOVE: &str = "test.move-details-border";

/// Returns the shell with tests, and its window, which is `width` wide.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn open_with_width(width: f32) -> (TestExplorerShell, VisualTestContext) {
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let window = shell.open_window();
    window.simulate_resize(size(px(width), px(1600.0)));
    window.run_until_parked();
    (shell, window)
}

/// Returns the share of the list as the window's state has it.
fn list_share(shell: &TestExplorerShell) -> f64 {
    shell.window_state("listShare").as_f64().unwrap_or(f64::NAN)
}

/// Presses the middle of the border and moves the pointer by `distance` with the button down. Returns where the pointer is then.
fn begin_drag(window: &mut VisualTestContext, distance: Point<Pixels>) -> Point<Pixels> {
    let start = bounds_of(window, BORDER).center();
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + distance, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    start + distance
}

/// Drags the border by `distance`, and returns where it was drawn before and after.
fn drag(window: &mut VisualTestContext, distance: Point<Pixels>) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let before = bounds_of(window, BORDER);
    let end = begin_drag(window, distance);
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    (before, bounds_of(window, BORDER))
}

/// Covers TESTEXP-006 and TESTEXP-001: beside the list the border follows the pointer to the side, and in a narrow window down. The state says the share and
/// where the details are.
#[test]
fn border_when_dragged_should_follow_the_pointer_in_both_arrangements() {
    let cases =
        [(1600.0, "right", point(px(-90.0), px(25.0)), point(px(-90.0), px(0.0))), (600.0, "below", point(px(25.0), px(40.0)), point(px(0.0), px(40.0)))];
    for (width, place, distance, expected) in cases {
        // Arrange
        let (shell, mut window) = open_with_width(width);
        let share_before = list_share(&shell);

        // Act
        let (before, after) = drag(&mut window, distance);

        // Assert
        assert_eq!(shell.window_state("detailsPlace"), json!(place));
        let missed = after.origin - before.origin - expected;
        assert!(missed.x.abs() <= px(1.0) && missed.y.abs() <= px(1.0), "{place}: from {before:?} to {after:?}");
        let has_grown = expected.x + expected.y > px(0.0);
        assert_eq!(list_share(&shell) > share_before, has_grown, "{place}: from {share_before} to {}", list_share(&shell));
    }
}

/// Covers TESTEXP-006: the border stays where it was let go, and where it was when Esc was pressed. The pointer moves nothing afterwards.
#[test]
fn border_when_the_drag_is_over_should_stay_where_it_is() {
    for is_ended_by_escape in [false, true] {
        // Arrange
        let (shell, mut window) = open_with_width(1600.0);
        let end = begin_drag(&mut window, point(px(-60.0), px(0.0)));
        if is_ended_by_escape {
            press(&mut window, "escape");
        } else {
            window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        }
        let share = list_share(&shell);

        // Act
        window.simulate_mouse_move(end - point(px(200.0), px(0.0)), None, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert!(share < 0.52, "the drag has moved the border: {share}");
        assert!((list_share(&shell) - share).abs() < f64::EPSILON, "ended by Esc: {is_ended_by_escape}, {share} and then {}", list_share(&shell));
    }
}

/// Covers TESTEXP-006: however far the border is dragged, a part of the list and of the details stays.
#[test]
fn border_when_dragged_out_of_the_window_should_leave_room_for_both_parts() {
    // Arrange
    let (shell, mut window) = open_with_width(1600.0);

    // Act
    drag(&mut window, point(px(-3000.0), px(0.0)));
    let least = list_share(&shell);
    drag(&mut window, point(px(3000.0), px(0.0)));
    let most = list_share(&shell);

    // Assert
    assert_eq!((least, most), (0.05, 0.95));
}

/// Covers TESTEXP-006 and AGENTS.md rules 22 and 61: the command moves the border also while no window is drawn, and keeps the share within its limits. The
/// share is 0.52 at first.
#[test]
fn move_details_border_when_run_without_a_window_should_change_the_share() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let at_first = (shell.window_state("listShare"), shell.window_state("detailsPlace"));

    // Act
    let shares = ["0.3", "0", "1"].map(|share| (shell.run(MOVE, &[("share", share)]), shell.window_state("listShare")));

    // Assert
    assert_eq!(at_first, (json!(0.52), json!("right")));
    assert_eq!(shares, [json!(0.3), json!(0.05), json!(0.95)].map(|share| (CommandOutcome::Completed, share)));
}

/// Covers TESTEXP-006: a share that is no number, or none at all, is refused and changes nothing.
#[test]
fn move_details_border_when_the_share_is_no_number_should_fail_and_change_nothing() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let cases: [&[(&str, &str)]; 5] = [&[], &[("share", "")], &[("share", "half")], &[("share", "NaN")], &[("share", "inf")]];

    for arguments in cases {
        // Act
        let outcome = shell.run(MOVE, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{arguments:?}: {outcome:?}");
        assert_eq!(shell.window_state("listShare"), json!(0.52), "{arguments:?}");
    }
}

/// Covers TESTEXP-006: a window that gets narrow keeps the share that the user gave the list, now of the height, and has it again when it is wide.
#[test]
fn window_when_its_width_changes_should_keep_the_share() {
    // Arrange
    let (shell, window) = open_with_width(1600.0);
    shell.run(MOVE, &[("share", "0.3")]);

    // Act
    let places: [(Value, Value); 2] = [600.0, 1600.0].map(|width| {
        window.simulate_resize(size(px(width), px(1600.0)));
        window.run_until_parked();
        (shell.window_state("detailsPlace"), shell.window_state("listShare"))
    });

    // Assert
    assert_eq!(places, [(json!("below"), json!(0.3)), (json!("right"), json!(0.3))]);
}

/// Covers SCROLLBAR-001 and SCROLLBAR-006: details that are longer than their place have a scroll bar with an arrow at each end, and shorter ones have none.
#[test]
fn details_when_they_are_too_long_should_have_a_scroll_bar_with_arrows() {
    // Arrange
    let (shell, mut window) = open_with_width(1600.0);
    let message = "one line of the message\n".repeat(20);
    shell.report(vec![report_of(&sample_tests(), "Starts_at_zero", TestState::Failed, 300_000, Some(&message))]);
    shell.select("Starts_at_zero", "only");
    let parts = ["test-explorer-details-text-scroll-arrow-up", "test-explorer-details-text-scroll-thumb", "test-explorer-details-text-scroll-arrow-down"];
    let mut drawn_at = |height: f32| {
        window.simulate_resize(size(px(1600.0), px(height)));
        window.run_until_parked();
        parts.map(|part| window.debug_bounds(part).is_some())
    };

    // Act
    let (high, low) = (drawn_at(3_000.0), drawn_at(1_000.0));

    // Assert
    assert_eq!((high, low), ([false; 3], [true; 3]));
}
