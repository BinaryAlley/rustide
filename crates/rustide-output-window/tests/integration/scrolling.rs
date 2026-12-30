//! Integration tests for scrolling along long lines, and for what a drag does outside the text (OUTPUT-004, OUTPUT-030, OUTPUT-043).

use gpui::{Focusable as _, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use serde_json::json;

use crate::output_window_shell::{OutputWindowShell, numbered, plain};

/// Returns the first characters on the screen of the line `index`, as the place that a click at its left side gives the caret.
fn first_column(shell: &mut OutputWindowShell, index: usize) -> Option<usize> {
    let row = shell.row(index)?;
    shell.window.simulate_click(point(row.left() + px(1.0), row.center().y), Modifiers::none());
    shell.window.run_until_parked();
    shell.caret().map(|(_, column)| column)
}

/// Turns the wheel over the text by `delta` lines to the sides and up, with `modifiers` held.
fn turn_wheel(shell: &mut OutputWindowShell, delta: Point<f32>, modifiers: Modifiers) {
    let position = shell.bounds("output-text").center();
    shell.window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(delta), modifiers, ..ScrollEvent::default() });
    shell.window.run_until_parked();
}

/// Presses the left button at `start`, moves to `end` and lets go.
fn drag(shell: &mut OutputWindowShell, start: Point<Pixels>, end: Point<Pixels>) {
    shell.window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    shell.window.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    shell.window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    shell.window.run_until_parked();
}

/// Covers OUTPUT-043: with Shift, and with a wheel that tilts, the text scrolls along its lines; with Ctrl, which zooms in the editor, it stays.
#[test]
fn turn_wheel_when_a_line_is_long_should_scroll_along_it() {
    let cases = [(point(0.0, -3.0), Modifiers::shift(), true), (point(-3.0, 0.0), Modifiers::none(), true), (point(0.0, -3.0), Modifiers::control(), false)];
    for (delta, modifiers, scrolls) in cases {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines([plain(&"abcde ".repeat(1_000)), plain("short")]).expect("the shell can be set up");

        // Act
        turn_wheel(&mut shell, delta, modifiers);

        // Assert
        let column = first_column(&mut shell, 0);
        assert_eq!(column > Some(0), scrolls, "delta: {delta:?}, modifiers: {modifiers:?}, column: {column:?}");
    }
}

/// Covers OUTPUT-004 and OUTPUT-043: the thumb of the horizontal bar goes to the end of the longest line and back, and a press beside it scrolls by a page.
#[test]
fn horizontal_scroll_bar_when_used_should_scroll_along_the_lines() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines([plain(&"abcde ".repeat(1_000))]).expect("the shell can be set up");
    let bar = shell.bounds("output-horizontal-scroll-bar");
    let thumb_center = |read: &mut OutputWindowShell| read.bounds("output-horizontal-scroll-thumb").center();

    // Act
    let arrow = shell.bounds("output-horizontal-scroll-arrow-right");
    let press = point(arrow.left() - px(2.0), bar.center().y);
    shell.window.simulate_click(press, Modifiers::none());
    shell.window.run_until_parked();
    let after_a_page = first_column(&mut shell, 0);
    let grabbed = thumb_center(&mut shell);
    drag(&mut shell, grabbed, point(bar.right(), bar.center().y));
    let at_the_end = first_column(&mut shell, 0);
    let grabbed_again = thumb_center(&mut shell);
    drag(&mut shell, grabbed_again, point(bar.left(), bar.center().y));
    let at_the_start = first_column(&mut shell, 0);

    // Assert
    assert!(Some(0) < after_a_page && after_a_page < at_the_end, "after a page: {after_a_page:?}, at the end: {at_the_end:?}");
    assert!(at_the_end > Some(5_000), "the end of the line is not reached: {at_the_end:?}");
    assert_eq!(at_the_start, Some(0));
}

/// Covers OUTPUT-004 and OUTPUT-021: a press beside the thumb scrolls by a page towards it.
#[test]
fn vertical_scroll_bar_when_pressed_beside_the_thumb_should_scroll_by_a_page() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
    let arrow = shell.bounds("output-vertical-scroll-arrow-up");
    let before = shell.number("firstVisibleLine").expect("the state says which line is first");
    let page = shell.wholly_visible_lines().len();

    // Act
    shell.window.simulate_click(point(arrow.center().x, arrow.bottom() + px(2.0)), Modifiers::none());
    shell.window.run_until_parked();

    // Assert
    let after = shell.number("firstVisibleLine").expect("the state says which line is first");
    assert!(after < before && before - after <= page, "{before} became {after}, with {page} lines in view");
    assert_eq!(shell.field("isFollowing"), json!(false));
}

/// Covers SCROLLBAR-010 and SCROLLBAR-014: a press on an arrow scrolls by one line, gives the window the focus, and leaves the caret where it is.
#[test]
fn scroll_arrow_when_pressed_without_the_focus_should_scroll_by_a_line_and_take_it() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
    let view = shell.view.clone();
    let (caret, before) = (shell.caret(), shell.number("firstVisibleLine").expect("the state says which line is first"));
    shell.window.update(|window, app| window.blur(app));

    // Act
    shell.click("output-vertical-scroll-arrow-up");

    // Assert
    let has_focus = shell.window.update(|window, app| view.read(app).focus_handle(app).is_focused(window));
    assert!(has_focus, "the window does not have the focus");
    assert_eq!((shell.number("firstVisibleLine"), shell.caret()), (before.checked_sub(1), caret));
}

/// Covers OUTPUT-030: a drag above the text scrolls towards the pointer and goes on selecting, also to the side.
#[test]
fn drag_when_the_pointer_leaves_the_text_should_scroll_and_select_on() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
    let area = shell.bounds("output-text");
    let before = shell.number("firstVisibleLine").expect("the state says which line is first");

    // Act
    shell.window.simulate_mouse_down(area.center(), MouseButton::Left, Modifiers::none());
    for step in 0..6_u8 {
        shell.window.simulate_mouse_move(point(area.left() - px(5.0), area.top() - px(5.0 + f32::from(step))), MouseButton::Left, Modifiers::none());
    }
    shell.window.simulate_mouse_up(area.origin, MouseButton::Left, Modifiers::none());
    shell.window.run_until_parked();

    // Assert
    let after = shell.number("firstVisibleLine").expect("the state says which line is first");
    assert_eq!(before - after, 6);
    assert_eq!(shell.caret(), Some((after, 0)));
    let copied = shell.copy();
    assert!(copied.lines().count() > 6, "only this was selected: {copied}");
}

/// Covers OUTPUT-030: a third click selects the whole line.
#[test]
fn click_text_when_clicked_three_times_should_select_the_line() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines([plain("one two three"), plain("four")]).expect("the shell can be set up");
    let position = shell.point_in((0, 5));

    // Act
    for click_count in 1..=3 {
        shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count, first_mouse: false });
        shell.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    }
    shell.window.run_until_parked();

    // Assert
    assert_eq!(shell.copy(), "one two three");
}
