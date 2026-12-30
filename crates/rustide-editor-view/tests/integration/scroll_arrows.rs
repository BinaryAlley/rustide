//! Integration tests for the arrows of the scroll bars of an editor (EDITOR-036, EDITOR-039, EDITOR-138): in a document, in the panes of a split editor
//! (SPLIT-009) and in a peek view (PEEK-005).

use std::time::Duration;

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use serde_json::{Value, json};

use crate::{
    horizontal_scroll_bar::{THUMB, TRACK, beside, first_line_inside, is_near, wide_peek_shell, wide_shell},
    peek_definition::peek,
    split_editor::{bounds, drag, shell_with_navigation_bar},
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// Where things begin and end from the top of the window, in logical pixels.
type Spans = Vec<(f32, f32)>;

/// The arrow at the top of the vertical scroll bar.
const UP: &str = "editor-scroll-arrow-up";

/// The arrow at its bottom.
const DOWN: &str = "editor-scroll-arrow-down";

/// The arrow at the left end of the horizontal scroll bar.
const LEFT: &str = "editor-scroll-arrow-left";

/// The arrow at its right end.
const RIGHT: &str = "editor-scroll-arrow-right";

/// The horizontal scroll bar with its arrows.
const BAR: &str = "editor-horizontal-scroll-bar";

/// The setting that says where the horizontal bar is.
const LOCATION: &str = "editor.horizontal-scroll-bar-location";

/// Returns how many lines and columns the document is scrolled down and to the right.
fn scrolled(shell: &SurfaceShell) -> (f32, f32) {
    shell.read(|surface, app| surface.scroll_place(app).map_or((f32::NAN, f32::NAN), |place| (place.rows(), place.columns())))
}

/// Returns whether two numbers of lines or columns are the same.
fn is_same(first: f32, second: f32) -> bool {
    (first - second).abs() < 0.01
}

/// Presses the left button in the middle of the arrow `arrow` and keeps it down. Returns where that is.
fn hold(shell: &mut SurfaceShell, arrow: &'static str) -> Point<Pixels> {
    let place = bounds(shell, arrow).center();
    drag(shell, place, &[], false);
    place
}

/// Releases the left button at `place`.
fn release(shell: &mut SurfaceShell, place: Point<Pixels>) {
    shell.window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    shell.draw();
}

/// Lets `milliseconds` pass, in steps short enough that everything that waits meanwhile comes in turn.
fn wait(shell: &mut SurfaceShell, milliseconds: u64) {
    for _ in 0..milliseconds / 10 {
        shell.window.executor().advance_clock(Duration::from_millis(10));
        shell.window.run_until_parked();
    }
    shell.draw();
}

/// Scrolls the text in the middle of the window by `lines` down and `columns` to the right with the wheel.
fn turn_wheel(shell: &mut SurfaceShell, lines: f32, columns: f32) {
    let position = bounds(shell, "editor-text-area").center();
    shell.window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(point(-columns, -lines)), ..ScrollEvent::default() });
    shell.draw();
}

/// Returns the places of the caret's mark in the scroll bars and of their thumbs, in logical pixels, those of the vertical bar at the right of `area`.
fn marks_beside(shell: &mut SurfaceShell, area: Bounds<Pixels>) -> (Spans, Spans) {
    let scale = shell.window.update(|window, _| window.scale_factor());
    let bar_left = f32::from(area.right()) - Theme::dark().metrics.editor_scroll_bar_width.get();
    let mut beside = |color| {
        let painted = shell.painted(color).into_iter().map(|quad| quad.bounds).filter(|quad| quad.left().as_f32() / scale >= bar_left - 1.0);
        painted.map(|quad| (quad.top().as_f32() / scale, quad.bottom().as_f32() / scale)).collect::<Vec<_>>()
    };
    let marks = beside(|colors| colors.scroll_bar_caret_mark);
    // A thumb under the pointer is lighter (SCROLLBAR-001).
    let thumbs = beside(|colors| colors.scroll_bar_thumb);
    (marks, if thumbs.is_empty() { beside(|colors| colors.scroll_bar_thumb_lit) } else { thumbs })
}

/// Returns how many parts are painted in `color` that hold `place`.
fn painted_at(shell: &mut SurfaceShell, place: Point<Pixels>, color: fn(&ThemeColors) -> ThemeColor) -> usize {
    let scale = shell.window.update(|window, _| window.scale_factor());
    shell.painted(color).into_iter().filter(|quad| quad.bounds.contains(&place.scale(scale))).count()
}

/// Covers SCROLLBAR-001, THEMEDARK-812 and THEMEDARK-813: in an editor as elsewhere, an arrow is filled and a thumb is lighter while the pointer is on it, and
/// while it is held with the pointer elsewhere.
#[test]
fn scroll_bar_part_when_under_the_pointer_or_held_should_be_lit() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    let text = bounds(&mut shell, "editor-text-area");
    let up = bounds(&mut shell, UP).center();
    // The middle stays on the thumb when the arrows scroll by a step.
    let (thumb_top, thumb_bottom) = marks_beside(&mut shell, text).1[0];
    let vertical_thumb = point(up.x, px(f32::midpoint(thumb_top, thumb_bottom)));
    let arrows = [UP, DOWN, LEFT, RIGHT].map(|arrow| bounds(&mut shell, arrow).center());
    let horizontal_thumb = bounds(&mut shell, THUMB).center();
    let lit: fn(&ThemeColors) -> ThemeColor = |colors| colors.scroll_bar_arrow_lit_fill;
    let lit_thumb: fn(&ThemeColors) -> ThemeColor = |colors| colors.scroll_bar_thumb_lit;
    let parts = arrows.map(|place| (place, lit)).into_iter().chain([(vertical_thumb, lit_thumb), (horizontal_thumb, lit_thumb)]);

    for (place, color) in parts {
        // Act
        let before = painted_at(&mut shell, place, color);
        shell.window.simulate_mouse_move(place, None, Modifiers::none());
        shell.draw();
        let under_the_pointer = painted_at(&mut shell, place, color);
        shell.window.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
        // Just beside the bar, so that a thumb that follows stays where it is.
        let elsewhere = if place.y > text.bottom() { point(place.x, text.center().y) } else { point(text.center().x, place.y) };
        shell.window.simulate_mouse_move(elsewhere, Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        let held = painted_at(&mut shell, place, color);
        release(&mut shell, elsewhere);
        shell.window.simulate_mouse_move(elsewhere, None, Modifiers::none());
        shell.draw();

        // Assert
        assert_eq!([before, under_the_pointer, held, painted_at(&mut shell, place, color)], [0, 1, 1, 0], "{place:?}");
    }
}

/// Covers EDITOR-036, EDITOR-039 and PEEK-005: both bars have an arrow at each end, with the track of the horizontal one between them, in both places of that
/// bar, in a document and in a peek view.
#[test]
fn scroll_bars_when_drawn_should_have_an_arrow_at_each_end() {
    for is_peek in [false, true] {
        for place in ["in-bottom-bar", "above-bottom-bar"] {
            // Arrange
            let shell = if is_peek { wide_peek_shell(false, true) } else { wide_shell(place) };
            let mut shell = shell.expect("the window can be opened");

            // Act
            shell.fixture.choose_setting(LOCATION, json!(place));
            shell.draw();
            let [text, up, down, bar, left, track, right, thumb] =
                ["editor-text-area", UP, DOWN, BAR, LEFT, TRACK, RIGHT, THUMB].map(|selector| bounds(&mut shell, selector));

            // Assert
            let case = format!("in a peek view: {is_peek}, {place}");
            let metrics = Theme::dark().metrics;
            let across = px(metrics.editor_scroll_bar_width.get());
            assert!(is_near(up.top(), text.top()) && is_near(up.right(), text.right()), "{case}: {up:?} in {text:?}");
            assert!(is_near(down.bottom(), text.bottom()) && is_near(down.right(), text.right()), "{case}: {down:?} in {text:?}");
            assert!(is_near(up.size.width, across) && is_near(down.size.width, across), "{case}: as wide as the bar");
            assert!(up.size.height > px(5.0) && is_near(up.size.height, down.size.height), "{case}: {up:?}, {down:?}");
            assert!(is_near(left.left(), bar.left()) && is_near(left.right(), track.left()), "{case}: {left:?}, {track:?} in {bar:?}");
            assert!(is_near(right.right(), bar.right()) && is_near(right.left(), track.right()), "{case}: {track:?}, {right:?} in {bar:?}");
            assert!(is_near(left.size.width, up.size.height) && is_near(right.size.width, up.size.height), "{case}: {left:?}, {right:?}");
            assert!(is_near(thumb.left(), track.left()), "{case}: the thumb is at the start of the track: {thumb:?} in {track:?}");
        }
    }
}

/// Covers EDITOR-036 and EDITOR-037: the thumb and the mark of the caret's line keep to the track between the arrows, at the start and at the end of the text.
#[test]
fn vertical_track_when_the_text_is_at_an_end_should_lie_between_the_arrows() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    let (text, up, down) = (bounds(&mut shell, "editor-text-area"), bounds(&mut shell, UP), bounds(&mut shell, DOWN));

    // Act
    let (first_marks, first_thumbs) = marks_beside(&mut shell, text);
    shell.run("editor.caret-document-end", &[]);
    turn_wheel(&mut shell, 1_000.0, 0.0);
    let (last_marks, last_thumbs) = marks_beside(&mut shell, text);

    // Assert
    let (start, end) = (f32::from(up.bottom()), f32::from(down.top()));
    assert_eq!((first_marks.len(), first_thumbs.len(), last_marks.len(), last_thumbs.len()), (1, 1, 1, 1));
    assert!((first_thumbs[0].0 - start).abs() <= 1.0, "the thumb begins below the arrow: {first_thumbs:?}, {start}");
    assert!((last_thumbs[0].1 - end).abs() <= 1.0, "the thumb ends above the arrow: {last_thumbs:?}, {end}");
    for (top, bottom) in [first_marks[0], last_marks[0]] {
        assert!(top >= start - 1.0 && bottom <= end + 1.0, "the mark {top} to {bottom} is between {start} and {end}");
    }
    assert!(last_marks[0].0 > first_marks[0].0);
}

/// Covers EDITOR-138: a press on each arrow scrolls by one line, or by the same distance to either side, gives the editor the keyboard and moves no caret.
#[test]
fn arrow_when_pressed_should_scroll_one_step() {
    for place in ["in-bottom-bar", "above-bottom-bar"] {
        let mut side_steps = Vec::new();
        for (arrow, change, side) in [(UP, -1.0, 0.0), (DOWN, 1.0, 0.0), (LEFT, 0.0, -1.0), (RIGHT, 0.0, 1.0)] {
            // Arrange
            let mut shell = wide_shell(place).expect("the window can be opened");
            turn_wheel(&mut shell, 10.0, 20.0);
            let (before, caret) = (scrolled(&shell), shell.fixture.selection());

            // Act
            let pressed = hold(&mut shell, arrow);
            let after = scrolled(&shell);
            release(&mut shell, pressed);
            wait(&mut shell, 1_000);

            // Assert
            assert!(is_same(after.0, before.0 + change), "{place}, {arrow}: {after:?} after {before:?}");
            if is_same(side, 0.0) {
                assert!(is_same(after.1, before.1), "{place}, {arrow}: {after:?} after {before:?}");
            } else {
                side_steps.push((after.1 - before.1) * side);
            }
            assert_eq!(scrolled(&shell), after, "{place}, {arrow}: nothing goes on after the release");
            assert_eq!(shell.fixture.selection(), caret, "{place}, {arrow}: the caret stays");
        }
        assert!(side_steps[0] > 0.0 && is_same(side_steps[0], side_steps[1]), "{place}: as far to the left as to the right: {side_steps:?}");
    }
}

/// Covers EDITOR-138: an arrow that is held scrolls on after a pause, rests while the pointer is off it, and goes on when the pointer is back.
#[test]
fn arrow_when_held_should_scroll_on_while_the_pointer_is_over_it() {
    for (arrow, is_vertical) in [(DOWN, true), (RIGHT, false)] {
        // Arrange
        let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
        let steps = |window: &SurfaceShell| if is_vertical { scrolled(window).0 } else { scrolled(window).1 };

        // Act
        let place = hold(&mut shell, arrow);
        let first = steps(&shell);
        wait(&mut shell, 200);
        let in_the_pause = steps(&shell);
        wait(&mut shell, 600);
        let held = steps(&shell);
        shell.window.simulate_mouse_move(beside(place, -200.0), Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        wait(&mut shell, 600);
        let off_the_arrow = steps(&shell);
        shell.window.simulate_mouse_move(place, Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        wait(&mut shell, 300);
        let back = steps(&shell);
        release(&mut shell, place);
        wait(&mut shell, 600);

        // Assert
        assert!(first > 0.0 && is_same(in_the_pause, first), "{arrow}: one step before the pause ends: {first}, {in_the_pause}");
        assert!(held > in_the_pause + 3.0, "{arrow}: it goes on: {held}");
        assert!(is_same(off_the_arrow, held), "{arrow}: it rests while the pointer is elsewhere: {off_the_arrow}, {held}");
        assert!(back > off_the_arrow + 1.0, "{arrow}: it goes on again: {back}");
        assert!(is_same(steps(&shell), back), "{arrow}: the release ends it");
    }
}

/// Covers EDITOR-138, EDITOR-029 and EDITOR-137: an arrow that is held stops where the view cannot scroll further, and stays there when it is pressed again.
#[test]
fn arrow_when_held_to_an_end_should_stop_there() {
    // Arrange
    let mut shell = SurfaceShell::new("Few.txt", &format!("{}\n{}", "x".repeat(300), numbered_lines(9))).expect("the window can be opened");
    shell.fixture.choose_setting(LOCATION, json!("in-bottom-bar"));
    shell.draw();

    // Act
    let mut ends = Vec::new();
    for arrow in [DOWN, RIGHT, UP, LEFT] {
        let place = hold(&mut shell, arrow);
        wait(&mut shell, 20_000);
        let (end, thumb) = (scrolled(&shell), bounds(&mut shell, THUMB));
        release(&mut shell, place);
        shell.window.simulate_click(place, Modifiers::none());
        shell.draw();
        ends.push((end, scrolled(&shell), thumb));
    }

    // Assert
    let track = bounds(&mut shell, TRACK);
    let is_at = |(rows, _): (f32, f32), expected: f32| is_same(rows, expected);
    assert!(is_at(ends[0].0, 10.0), "the last line is at the top: {:?}", ends[0]);
    assert!(ends[1].0.1 > 1.0 && is_near(ends[1].2.right(), track.right()), "the thumb is at the right end of {track:?}: {:?}", ends[1]);
    assert!(is_at(ends[2].0, 0.0) && is_same(ends[3].0.1, 0.0), "{ends:?}");
    assert!(is_near(ends[3].2.left(), track.left()), "the thumb is at the left end of {track:?}: {:?}", ends[3]);
    for (end, pressed_again, _) in ends {
        assert_eq!(pressed_again, end, "nothing scrolls past the end");
    }
}

/// Covers EDITOR-138 and EDITOR-137: to the right, a view that is past the text already stays where it is.
#[test]
fn right_arrow_when_the_view_is_past_the_text_should_leave_it_there() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    turn_wheel(&mut shell, 0.0, 2_000.0);
    let before = scrolled(&shell);

    // Act
    let place = hold(&mut shell, RIGHT);
    wait(&mut shell, 1_000);
    release(&mut shell, place);

    // Assert
    assert_eq!(scrolled(&shell), before);
}

/// Covers EDITOR-138 and EDITOR-136: the horizontal bar stays while its arrow is held, also when nothing needs it any more, and goes away at the release.
#[test]
fn left_arrow_when_held_until_the_bar_is_not_needed_should_keep_it_until_the_release() {
    for location in ["in-bottom-bar", "above-bottom-bar"] {
        // Arrange
        let mut shell = SurfaceShell::new("Short.txt", "short\n").expect("the window can be opened");
        shell.fixture.choose_setting(LOCATION, json!(location));
        turn_wheel(&mut shell, 0.0, 3.0);
        let bar = bounds(&mut shell, BAR);

        // Act
        let place = hold(&mut shell, LEFT);
        wait(&mut shell, 2_000);
        let (at_the_start, held_bar) = (scrolled(&shell), bounds(&mut shell, BAR));
        release(&mut shell, place);

        // Assert
        assert!(bar.size.width > px(0.0), "{location}: {bar:?}");
        assert!(is_same(at_the_start.1, 0.0), "{location}: {at_the_start:?}");
        assert_eq!(held_bar, bar, "{location}");
        assert_eq!(shell.window.debug_bounds(BAR), None, "{location}");
    }
}

/// Covers EDITOR-138: when the button was released where the window did not hear of it, the next move of the pointer ends the scrolling.
#[test]
fn arrow_when_the_release_was_not_heard_should_stop_with_the_next_move() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    let place = hold(&mut shell, DOWN);
    wait(&mut shell, 600);

    // Act
    shell.window.simulate_mouse_move(place, None, Modifiers::none());
    shell.draw();
    let after = scrolled(&shell);
    wait(&mut shell, 1_000);

    // Assert
    assert_eq!(scrolled(&shell), after);
}

/// Covers EDITOR-137, SCROLLBAR-011 and SCROLLBAR-012: the track that is held beside the thumb pages on after a pause until the thumb is under the pointer, and
/// the release ends it.
#[test]
fn track_when_held_should_page_until_the_thumb_is_there() {
    for is_vertical in [true, false] {
        // Arrange
        let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
        let steps = |window: &SurfaceShell| if is_vertical { scrolled(window).0 } else { scrolled(window).1 };
        let (text, up, down, track) = (bounds(&mut shell, "editor-text-area"), bounds(&mut shell, UP), bounds(&mut shell, DOWN), bounds(&mut shell, TRACK));
        let pressed = if is_vertical { point(up.center().x, down.top() - px(40.0)) } else { point(track.right() - px(40.0), track.center().y) };

        // Act
        drag(&mut shell, pressed, &[], false);
        let first = steps(&shell);
        wait(&mut shell, 200);
        let in_the_pause = steps(&shell);
        wait(&mut shell, 20_000);
        let rested = steps(&shell);
        wait(&mut shell, 1_000);
        let still = steps(&shell);
        let (_, thumbs) = marks_beside(&mut shell, text);
        let thumb = bounds(&mut shell, THUMB);
        release(&mut shell, pressed);
        wait(&mut shell, 1_000);

        // Assert
        assert!(first > 0.0 && is_same(in_the_pause, first), "vertical: {is_vertical}: {first}, {in_the_pause}");
        assert!(rested >= first && is_same(still, rested) && is_same(steps(&shell), rested), "vertical: {is_vertical}: {rested}, {still}");
        let (start, end, pointer) =
            if is_vertical { (thumbs[0].0, thumbs[0].1, f32::from(pressed.y)) } else { (thumb.left().into(), thumb.right().into(), f32::from(pressed.x)) };
        assert!(start - 1.0 <= pointer && pointer <= end + 1.0, "vertical: {is_vertical}: the thumb is from {start} to {end}, the pointer at {pointer}");
    }
}

/// Covers EDITOR-138: a document that goes out of view while its arrow is held does not scroll on.
#[test]
fn arrow_when_another_document_is_shown_should_stop() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    hold(&mut shell, DOWN);
    wait(&mut shell, 600);

    // Act
    shell.fixture.open("Else.txt", "else\n").expect("the file can be opened");
    shell.draw();
    let after = scrolled(&shell);
    wait(&mut shell, 1_000);

    // Assert
    assert!(after.0 > 1.0, "it was scrolling: {after:?}");
    assert_eq!(scrolled(&shell), after);
}

/// Covers SPLIT-009, SPLIT-013 and EDITOR-138: in a split editor the up arrow of the upper pane is at the top of the navigation bar's row, scrolls that pane
/// and gives it the focus, and the thumb of the pane begins at the top of its text. Without the navigation bar the arrow is beside the text.
#[test]
fn up_arrow_when_the_editor_is_split_should_be_where_the_upper_bar_begins() {
    for has_navigation_bar in [true, false] {
        // Arrange
        let mut shell = shell_with_navigation_bar().expect("the window can be opened");
        shell.fixture.choose_setting("editor.navigation-bar", json!(has_navigation_bar));
        shell.run("editor.scroll-line-down", &[]);
        shell.run("window.split-editor", &[]);
        let (upper, in_row) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "navigation-split-scroll-bar"));
        let top_of_bar = if has_navigation_bar { in_row } else { upper };
        let arrow = point(upper.right() - px(8.0), top_of_bar.top() + px(8.0));
        let first_line = |window: &SurfaceShell, pane: usize| window.fixture.state().pointer(&format!("/split/panes/{pane}/firstVisibleLine")).cloned();
        let before = [first_line(&shell, 0), first_line(&shell, 1)];

        // Act
        shell.window.simulate_click(arrow, Modifiers::none());
        shell.draw();
        let after = [first_line(&shell, 0), first_line(&shell, 1)];
        let thumbs = marks_beside(&mut shell, upper).1;

        // Assert
        let case = format!("navigation bar: {has_navigation_bar}");
        let track_top = f32::from(upper.top()) + if has_navigation_bar { 0.0 } else { 17.0 };
        assert_eq!(in_row.size.height > px(0.0), has_navigation_bar, "{case}");
        assert_eq!((before, after), ([Some(json!(2)), Some(json!(2))], [Some(json!(1)), Some(json!(2))]), "{case}");
        assert_eq!(shell.fixture.state().pointer("/split/focusedPane"), Some(&json!("upper")), "{case}");
        assert!(thumbs.first().is_some_and(|(top, _)| (top - track_top).abs() <= 1.0), "{case}: {thumbs:?}, the track begins at {track_top}");
    }
}

/// Covers SPLIT-007 and EDITOR-138: the arrows of a pane scroll their own pane, and the scrolling ends when the other pane gets the focus.
#[test]
fn arrow_when_the_other_pane_gets_the_focus_should_stop() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    shell.run("window.split-editor", &[]);
    let scroll_of =
        |window: &SurfaceShell, pane: usize| window.fixture.state().pointer(&format!("/split/panes/{pane}/firstVisibleLine")).and_then(Value::as_u64);
    hold(&mut shell, DOWN);
    wait(&mut shell, 600);

    // Act
    shell.run("window.next-split-pane", &[]);
    let after = [scroll_of(&shell, 0), scroll_of(&shell, 1)];
    wait(&mut shell, 1_000);

    // Assert
    assert!(after[0] == Some(1) && after[1] > Some(2), "the lower pane was scrolling: {after:?}");
    assert_eq!([scroll_of(&shell, 0), scroll_of(&shell, 1)], after);
}

/// Covers PEEK-005 and EDITOR-138: the arrows of a peek view scroll the editor inside, which gets the keyboard, and leave the document where it is.
#[test]
fn arrow_when_it_is_that_of_a_peek_view_should_scroll_the_editor_inside() {
    for (is_split, has_keyboard) in [(false, false), (false, true), (true, false)] {
        // Arrange
        let mut shell = wide_peek_shell(is_split, has_keyboard).expect("the window can be set up");
        let (before, document, thumb) = (first_line_inside(&shell), scrolled(&shell), bounds(&mut shell, THUMB));

        // Act
        let down = hold(&mut shell, DOWN);
        let one_step = first_line_inside(&shell);
        wait(&mut shell, 600);
        let held = first_line_inside(&shell);
        release(&mut shell, down);
        let right = hold(&mut shell, RIGHT);
        wait(&mut shell, 1_500);
        release(&mut shell, right);

        // Assert
        let case = format!("split: {is_split}, keyboard in the view: {has_keyboard}");
        assert_eq!(one_step, before.map(|line| line + 1), "{case}");
        assert!(held > one_step, "{case}: {held:?}");
        assert!(bounds(&mut shell, THUMB).left() > thumb.left(), "{case}: scrolled to the right");
        assert_eq!(scrolled(&shell), document, "{case}: the document stays");
        assert_eq!(peek(&shell.fixture)["hasKeyboard"], json!(true), "{case}");
    }
}

/// Covers EDITOR-036: an editor too low for both arrows draws nothing of the bar outside it, and its arrows still scroll.
#[test]
fn vertical_scroll_bar_when_the_editor_is_low_should_share_the_height_between_its_arrows() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    let text = bounds(&mut shell, "editor-text-area");
    let around = px(1_000.0) - text.size.height;

    for height in [24.0, 5.0] {
        // Act
        shell.window.simulate_resize(size(px(1_600.0), around + px(height)));
        shell.draw();
        let (low, up, down) = (bounds(&mut shell, "editor-text-area"), bounds(&mut shell, UP), bounds(&mut shell, DOWN));
        let (marks, thumbs) = marks_beside(&mut shell, low);
        let before = scrolled(&shell);
        shell.window.simulate_click(down.center(), Modifiers::none());
        shell.draw();

        // Assert
        assert!(is_near(low.size.height, px(height)), "{low:?}");
        assert!(is_near(up.size.height, px(height / 2.0)) && is_near(up.bottom(), down.top()), "{height}: {up:?}, {down:?}");
        assert!(marks.is_empty() && thumbs.is_empty(), "{height}: no room between the arrows: {marks:?}, {thumbs:?}");
        assert!(is_same(scrolled(&shell).0, before.0 + 1.0), "{height}");
    }
}
