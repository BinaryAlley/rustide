//! Integration tests for the width of the thumb in the horizontal scroll bar of the Output window (OUTPUT-064).

use gpui::{Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, point, px, size};
use rustide_workspace::{OutputEntry, OutputLimits};
use serde_json::json;

use crate::output_window_shell::{OutputWindowShell, TEXT_AREA, numbered, plain};

/// The horizontal scroll bar.
const BAR: &str = "output-horizontal-scroll-bar";

/// Its thumb.
const THUMB: &str = "output-horizontal-scroll-thumb";

/// Returns a line of `columns` letters.
fn wide(columns: usize) -> OutputEntry {
    plain(&"x".repeat(columns))
}

/// Returns a line of `columns` letters and 300 short ones under it.
fn wide_then_short(columns: usize) -> impl Iterator<Item = OutputEntry> {
    [wide(columns)].into_iter().chain(numbered(300))
}

/// Returns how wide the thumb is.
fn thumb_width(shell: &mut OutputWindowShell) -> Pixels {
    shell.bounds(THUMB).size.width
}

/// Returns where the part of the bar between its arrows begins and ends.
fn track(shell: &mut OutputWindowShell) -> (Pixels, Pixels) {
    (shell.bounds("output-horizontal-scroll-arrow-left").right(), shell.bounds("output-horizontal-scroll-arrow-right").left())
}

/// Returns whether the thumb is as wide as the bar between its arrows, which says that there is nothing to scroll.
fn fills_the_bar(shell: &mut OutputWindowShell) -> bool {
    let (start, end) = track(shell);
    (thumb_width(shell) - (end - start)).abs() < px(1.0)
}

/// Turns the wheel to the sides by `columns`, to the right when negative.
fn turn_sideways(shell: &mut OutputWindowShell, columns: f32) {
    let position = shell.bounds(TEXT_AREA).center();
    let delta = ScrollDelta::Lines(point(columns, 0.0));
    shell.window.simulate_event(ScrollEvent { position, delta, modifiers: Modifiers::none(), ..ScrollEvent::default() });
    shell.window.run_until_parked();
}

/// Covers OUTPUT-064: up and down, with the widest line on the screen and far from it, the thumb stays as it is. It tells that there is more to the side.
#[test]
fn render_when_scrolled_up_and_down_should_keep_the_horizontal_thumb() {
    // Arrange
    let lines = numbered(300).chain(wide_then_short(900)).chain(wide_then_short(500));
    let (mut shell, _output) = OutputWindowShell::with_lines(lines).expect("the shell can be set up");
    let (bar, at_the_end) = (shell.bounds(BAR), shell.bounds(THUMB));
    let mut seen: Vec<(String, Bounds<Pixels>)> = Vec::new();

    // Act
    let mut has_shown_the_widest = false;
    for step in 0..70 {
        shell.turn_wheel(15.0);
        has_shown_the_widest |= shell.drawn_lines().contains(&300);
        seen.push((format!("{step} times up"), shell.bounds(THUMB)));
    }
    shell.press("ctrl-home");
    seen.push(("at the start".to_owned(), shell.bounds(THUMB)));
    shell.press("ctrl-end");
    seen.push(("at the end again".to_owned(), shell.bounds(THUMB)));

    // Assert
    assert!(has_shown_the_widest, "the widest line was never on the screen");
    let widths: Vec<_> = seen.iter().map(|(case, thumb)| (case.as_str(), thumb.size.width)).collect();
    assert!(at_the_end.size.width < bar.size.width, "the widest line does not fit, but the thumb fills the bar; then: {widths:?}");
    for (case, thumb) in seen {
        assert_eq!(thumb, at_the_end, "{case}");
    }
}

/// Covers OUTPUT-064: to the sides the thumb moves and keeps its width, and it reaches the end of the bar with the end of the widest line, though the lines on
/// the screen are short.
#[test]
fn render_when_scrolled_along_the_widest_line_should_move_the_thumb_to_the_end_of_the_bar() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(wide_then_short(900)).expect("the shell can be set up");
    let ((start, end), before) = (track(&mut shell), shell.bounds(THUMB));

    // Act
    turn_sideways(&mut shell, -20.0);
    let between = shell.bounds(THUMB);
    turn_sideways(&mut shell, -5_000.0);
    let furthest = shell.bounds(THUMB);

    // Assert
    assert!((before.left() - start).abs() < px(1.0), "at first the thumb is at the start");
    assert!(before.left() < between.left() && between.left() < furthest.left(), "the thumb moves: {before:?}, {between:?}, {furthest:?}");
    assert!((furthest.right() - end).abs() < px(1.0), "the thumb reaches the end: {furthest:?} up to {end:?}");
    for thumb in [between, furthest] {
        assert!((thumb.size.width - before.size.width).abs() < px(1.0), "the thumb keeps its width: {before:?}, then {thumb:?}");
    }
}

/// Covers OUTPUT-064: only a line wider than all before makes the thumb smaller, whether the window follows the end or the user reads further up.
#[test]
fn render_when_a_wider_line_arrives_should_make_the_thumb_smaller() {
    for is_reading in [false, true] {
        // Arrange
        let (mut shell, output) = OutputWindowShell::with_lines(wide_then_short(500)).expect("the shell can be set up");
        if is_reading {
            shell.turn_wheel(100.0);
        }
        let mut widths = vec![thumb_width(&mut shell)];

        // Act
        for columns in [400, 500, 900, 600] {
            output.append(wide_then_short(columns));
            shell.settle();
            widths.push(thumb_width(&mut shell));
        }

        // Assert
        assert_eq!(shell.field("isFollowing"), json!(!is_reading));
        let [first, after_narrower, after_as_wide, after_wider, after_less_wide] = widths[..] else { panic!("not every width was read: {widths:?}") };
        assert_eq!((after_narrower, after_as_wide), (first, first), "no line was wider, while reading: {is_reading}");
        assert!(after_wider < first, "{first:?} became {after_wider:?}, while reading: {is_reading}");
        assert_eq!(after_less_wide, after_wider, "the widest line is still there, while reading: {is_reading}");
    }
}

/// Covers OUTPUT-064 and OUTPUT-042: once the widest line has been removed from the top, the thumb goes by the widest one left.
#[test]
fn render_when_the_widest_line_is_removed_from_the_top_should_make_the_thumb_larger() {
    // Arrange
    let limit = OutputLimits::default().maximum_line_count;
    let lines = [wide(900)].into_iter().chain(numbered(2_000)).chain([wide(500)]);
    let (mut shell, output) = OutputWindowShell::with_lines(lines).expect("the shell can be set up");
    let before = thumb_width(&mut shell);

    // Act
    output.append(numbered(limit - 1_000));
    shell.settle();

    // Assert
    let (after, bar) = (thumb_width(&mut shell), shell.bounds(BAR).size.width);
    assert!(shell.number("removedLineCount") > Some(0), "nothing was removed");
    assert!(before < after && after < bar, "{before:?} became {after:?} in a bar of {bar:?}");
}

/// Covers OUTPUT-064, OUTPUT-030 and OUTPUT-032: the bar is always there. Its thumb fills it while there is nothing to scroll, at first as well as after the
/// output was emptied, which is also what a new build does.
#[test]
fn render_when_the_output_is_emptied_should_fill_the_bar_with_the_thumb_until_a_wide_line_comes() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines([]).expect("the shell can be set up");
    let bar = shell.bounds(BAR);
    let mut seen = vec![("without a line", shell.bounds(BAR), fills_the_bar(&mut shell))];
    let steps = [
        ("with a short line", Some(5), false),
        ("with a wide line", Some(900), false),
        ("in a new build", Some(5), true),
        ("wide again", Some(900), false),
        ("cleared", None, true),
    ];

    // Act
    for (case, columns, empties) in steps {
        if empties {
            drop(output.clear());
        }
        output.append(columns.into_iter().flat_map(wide_then_short));
        shell.settle();
        seen.push((case, shell.bounds(BAR), fills_the_bar(&mut shell)));
    }

    // Assert
    for (case, shown, _) in &seen {
        assert_eq!(*shown, bar, "{case}: the bar stays where it is");
    }
    let fills: Vec<_> = seen.iter().map(|(case, _, is_filled)| (*case, *is_filled)).collect();
    let expected = [
        ("without a line", true),
        ("with a short line", true),
        ("with a wide line", false),
        ("in a new build", true),
        ("wide again", false),
        ("cleared", true),
    ];
    assert_eq!(fills, expected);
}

/// Covers OUTPUT-064: the wider the window, the larger the share of the widest line that shows, until all of it does.
#[test]
fn render_when_the_window_gets_wider_should_make_the_thumb_larger() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(wide_then_short(150)).expect("the shell can be set up");
    let mut shares = Vec::new();

    // Act
    for width in [500.0, 700.0, 3_000.0, 500.0] {
        shell.window.simulate_resize(size(px(width), px(800.0)));
        shell.settle();
        let (from, to) = track(&mut shell);
        shares.push(thumb_width(&mut shell) / (to - from));
    }

    // Assert
    let [narrow, wider, widest, narrow_again] = shares[..] else { panic!("not every share was read: {shares:?}") };
    assert!(narrow < wider && wider < widest, "{shares:?}");
    assert!((widest - 1.0).abs() < 0.01, "everything fits: {shares:?}");
    assert!((narrow_again - narrow).abs() < 0.01, "{shares:?}");
}

/// Covers OUTPUT-064: each output has its own widest line.
#[test]
fn render_when_another_output_is_chosen_should_go_by_its_widest_line() {
    // Arrange
    let (mut shell, _build) = OutputWindowShell::with_lines(wide_then_short(900)).expect("the shell can be set up");
    let other = shell.register("Tests").expect("the name is new");
    other.append(numbered(300));
    shell.settle();
    let mut seen = Vec::new();

    // Act
    for name in ["Build", "Tests", "Build"] {
        shell.run("output.select-source", &[("name", name)]);
        shell.settle();
        seen.push((shell.field("selected"), fills_the_bar(&mut shell)));
    }

    // Assert
    assert_eq!(seen, [(json!("Build"), false), (json!("Tests"), true), (json!("Build"), false)]);
}
