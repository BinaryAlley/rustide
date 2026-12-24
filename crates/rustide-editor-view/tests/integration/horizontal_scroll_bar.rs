//! Integration tests for the mouse on the scroll bars of an editor, above all the horizontal one (EDITOR-137): in a document, in the panes of a split editor
//! and in a peek view (PEEK-005).

use gpui::{Bounds, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_language::SymbolRelation;
use serde_json::{Value, json};

use crate::{
    peek_definition::{location, peek, peeking_shell_on},
    split_editor::{bounds, drag},
    text_surface_shell::{SurfaceShell, numbered_lines, place_of},
};

/// The horizontal scroll bar.
const BAR: &str = "editor-horizontal-scroll-bar";

/// The part of it that the thumb moves in, between the arrows.
pub(crate) const TRACK: &str = "editor-horizontal-scroll-track";

/// Its thumb.
pub(crate) const THUMB: &str = "editor-horizontal-scroll-thumb";

/// The setting that says where the bar is.
const LOCATION: &str = "editor.horizontal-scroll-bar-location";

/// The places that a bar can have.
const PLACES: [&str; 2] = ["in-bottom-bar", "above-bottom-bar"];

/// Returns a text whose first line does not fit in a window, with short lines after it.
fn wide_text() -> String {
    format!("{}\n{}", "x".repeat(600), numbered_lines(100))
}

/// Opens a window on [`wide_text`] with the scroll bar at `place`.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
pub(crate) fn wide_shell(place: &str) -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Wide.txt", &wide_text())?;
    shell.fixture.choose_setting(LOCATION, json!(place));
    shell.draw();
    Ok(shell)
}

/// Opens a window with a peek view on the file `Wide.cs`, in a split editor when `is_split` says so. The definition is on the third line of the file, which is
/// too wide for the view, and the keyboard is in the view when `has_keyboard` says so.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
pub(crate) fn wide_peek_shell(is_split: bool, has_keyboard: bool) -> Result<SurfaceShell, String> {
    let (mut shell, service, _target) = peeking_shell_on("class Use { Target target; }\nclass Other;\n")?;
    let wide = shell.fixture.file("Wide.cs", format!("// first\n// second\nclass Target; // {}\n{}", "x".repeat(600), numbered_lines(200)))?;
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&wide, 3, 7, 13)]);
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    if is_split {
        shell.run("window.split-editor", &[]);
    }
    shell.run("edit.peek-definition", &[]);
    if !has_keyboard {
        shell.run("editor.peek-switch-focus", &[]);
    }
    shell.draw();
    Ok(shell)
}

/// Returns `place` moved to the right by `distance` pixels.
pub(crate) fn beside(place: Point<Pixels>, distance: f32) -> Point<Pixels> {
    point(place.x + px(distance), place.y)
}

/// Returns whether two lengths are the same, but for rounding to pixels.
pub(crate) fn is_near(first: Pixels, second: Pixels) -> bool {
    f32::from(first - second).abs() <= 1.0
}

/// Turns the wheel with the pointer in the middle of the text, so that the view goes `columns` to the right.
fn scroll_right(shell: &mut SurfaceShell, columns: f32) {
    let position = bounds(shell, "editor-text-area").center();
    let delta = ScrollDelta::Lines(point(-columns, 0.0));
    shell.window.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    shell.draw();
}

/// Returns the first line in view of the editor inside the peek view, counted from 1.
pub(crate) fn first_line_inside(shell: &SurfaceShell) -> Option<u64> {
    peek(&shell.fixture).pointer("/editor/firstVisibleLine").and_then(Value::as_u64)
}

/// Covers EDITOR-137 and EDITOR-039: in both places of the bar the thumb follows the pointer, also when that leaves the bar, and the text with it.
#[test]
fn thumb_when_dragged_should_follow_the_pointer_and_scroll_the_text() {
    for place in PLACES {
        // Arrange
        let mut shell = wide_shell(place).expect("the window can be opened");
        let before = bounds(&mut shell, THUMB);
        let text_before = place_of(&mut shell, 100..101);
        let caret_before = shell.fixture.selection();

        // Act
        let above_the_bar = point(before.center().x + px(100.0), before.center().y - px(300.0));
        drag(&mut shell, before.center(), &[beside(before.center(), 20.0), above_the_bar], true);
        let after = bounds(&mut shell, THUMB);
        shell.window.simulate_mouse_move(before.center(), None, Modifiers::none());
        shell.draw();

        // Assert
        assert!(is_near(after.left(), before.left() + px(100.0)), "{place}: the thumb is under the pointer: {after:?}, before {before:?}");
        assert!(is_near(after.size.width, before.size.width), "{place}: {after:?}, before {before:?}");
        assert!(place_of(&mut shell, 100..101).x < text_before.x - px(50.0), "{place}: the text went to the left");
        assert_eq!(bounds(&mut shell, THUMB), after, "{place}: after the release the pointer moves nothing");
        assert_eq!(shell.fixture.selection(), caret_before, "{place}: the caret stays");
    }
}

/// Covers EDITOR-137: the thumb goes to both ends of the bar and no further, wherever the pointer goes.
#[test]
fn thumb_when_dragged_past_an_end_of_the_bar_should_stop_there() {
    // Arrange
    let mut shell = wide_shell("in-bottom-bar").expect("the window can be opened");
    let (track, thumb) = (bounds(&mut shell, TRACK), bounds(&mut shell, THUMB));

    // Act
    drag(&mut shell, thumb.center(), &[beside(thumb.center(), 5_000.0)], false);
    let at_the_end = bounds(&mut shell, THUMB);
    let end_of_the_line = place_of(&mut shell, 599..600);
    let text_area = bounds(&mut shell, "editor-text-area");
    shell.window.simulate_mouse_move(beside(thumb.center(), -5_000.0), Some(gpui::MouseButton::Left), Modifiers::none());
    shell.draw();
    let at_the_start = bounds(&mut shell, THUMB);

    // Assert
    assert!(track.size.width > thumb.size.width, "there is room to drag: {thumb:?} in {track:?}");
    assert!(is_near(at_the_end.right(), track.right()), "{at_the_end:?} in {track:?}");
    assert!(end_of_the_line.x > text_area.center().x && end_of_the_line.x < text_area.right(), "the widest line ends at the right: {end_of_the_line:?}");
    assert!(is_near(at_the_start.left(), track.left()), "{at_the_start:?} in {track:?}");
}

/// Covers EDITOR-137 and EDITOR-136: when the view is scrolled past the text, a drag back to the left leaves the bar and the width of the thumb as they are,
/// also where the bar is not needed any more, until the button is released.
#[test]
fn thumb_when_dragged_back_from_past_the_text_should_keep_the_bar_and_its_width_until_the_release() {
    for (text, is_needed_after) in [(wide_text(), true), ("short\n".to_owned(), false)] {
        for place in PLACES {
            // Arrange
            let mut shell = SurfaceShell::new("Text.txt", &text).expect("the window can be opened");
            shell.fixture.choose_setting(LOCATION, json!(place));
            scroll_right(&mut shell, 2_000.0);
            let (bar, track, thumb) = (bounds(&mut shell, BAR), bounds(&mut shell, TRACK), bounds(&mut shell, THUMB));
            let places = [-50.0, -200.0, -400.0, -5_000.0].map(|distance| beside(thumb.center(), distance));
            let mut seen: Vec<(Bounds<Pixels>, Bounds<Pixels>)> = Vec::new();

            // Act
            drag(&mut shell, thumb.center(), &[], false);
            for pointer in places {
                shell.window.simulate_mouse_move(pointer, Some(gpui::MouseButton::Left), Modifiers::none());
                shell.draw();
                seen.push((bounds(&mut shell, BAR), bounds(&mut shell, THUMB)));
            }
            shell.window.simulate_mouse_up(places[3], gpui::MouseButton::Left, Modifiers::none());
            shell.draw();

            // Assert
            let case = format!("{place}, needed at the start: {is_needed_after}");
            assert!(is_near(thumb.right(), track.right()) && thumb.size.width < track.size.width, "{case}: {thumb:?} in {track:?}");
            for (drawn_bar, drawn_thumb) in &seen {
                assert_eq!(*drawn_bar, bar, "{case}: the bar stays");
                assert!(is_near(drawn_thumb.size.width, thumb.size.width), "{case}: {drawn_thumb:?}, at first {thumb:?}");
            }
            assert!(is_near(seen[0].1.left(), thumb.left() - px(50.0)), "{case}: the thumb is under the pointer: {:?}, at first {thumb:?}", seen[0].1);
            assert!(is_near(seen[3].1.left(), track.left()), "{case}: the thumb is at the start: {:?}", seen[3].1);
            assert_eq!(shell.window.debug_bounds(BAR).is_some(), is_needed_after, "{case}: after the release");
        }
    }
}

/// Covers EDITOR-137: a press beside the thumb scrolls by a page toward the press, and no further than the text goes.
#[test]
fn horizontal_scroll_bar_when_pressed_beside_the_thumb_should_scroll_by_a_page() {
    for place in PLACES {
        // Arrange
        let mut shell = wide_shell(place).expect("the window can be opened");
        let (track, first) = (bounds(&mut shell, TRACK), bounds(&mut shell, THUMB));
        let (right_end, left_end) = (point(track.right() - px(2.0), track.center().y), point(track.left() + px(2.0), track.center().y));

        // Act
        shell.window.simulate_click(right_end, Modifiers::none());
        shell.draw();
        let second = bounds(&mut shell, THUMB);
        for _ in 0..10 {
            shell.window.simulate_click(right_end, Modifiers::none());
            shell.draw();
        }
        let last = bounds(&mut shell, THUMB);
        for _ in 0..10 {
            shell.window.simulate_click(left_end, Modifiers::none());
            shell.draw();
        }
        let back = bounds(&mut shell, THUMB);

        // Assert
        let moved = f32::from(second.left() - first.left());
        assert!((moved / f32::from(first.size.width) - 1.0).abs() < 0.05, "{place}: a page is as long as the thumb: {second:?} after {first:?}");
        assert!(is_near(last.right(), track.right()) && is_near(last.size.width, first.size.width), "{place}: at the end of the text: {last:?} in {track:?}");
        assert!(is_near(back.left(), first.left()), "{place}: at the start of the text again: {back:?}");
    }
}

/// Covers EDITOR-137, EDITOR-136 and SPLIT-013: the bar of each pane of a split editor scrolls its own pane, which gets the focus.
#[test]
fn thumb_when_the_editor_is_split_should_scroll_its_own_pane() {
    for (pane, selector, other, number) in [("upper", "editor-pane-upper", 1, 0), ("lower", "editor-pane-lower", 0, 1)] {
        for place in PLACES {
            // Arrange
            let mut shell = wide_shell(place).expect("the window can be opened");
            shell.run("window.split-editor", &[]);
            shell.draw();
            // Both panes have a bar at the same height above their bottom edge; the one that is found is that of the lower pane.
            let (thumb, lower, own) = (bounds(&mut shell, THUMB), bounds(&mut shell, "editor-pane-lower"), bounds(&mut shell, selector));
            let grabbed = point(thumb.center().x, own.bottom() - (lower.bottom() - thumb.center().y));
            let scrolled = |window: &SurfaceShell, index: usize| {
                window.fixture.state().pointer(&format!("/split/panes/{index}/scrollLeft")).and_then(Value::as_f64).unwrap_or(f64::NAN)
            };

            // Act
            drag(&mut shell, grabbed, &[beside(grabbed, 100.0)], true);

            // Assert
            assert!(thumb.size.width > px(0.0) && lower.contains(&thumb.center()), "{pane}, {place}: {thumb:?} in {lower:?}");
            assert!(scrolled(&shell, number) > 10.0, "{pane}, {place}: {}", scrolled(&shell, number));
            assert!(scrolled(&shell, other).abs() < 0.001, "{pane}, {place}: the other pane stays: {}", scrolled(&shell, other));
            assert_eq!(shell.fixture.state().pointer("/split/focusedPane"), Some(&json!(pane)), "{pane}, {place}");
        }
    }
}

/// Covers PEEK-005 and EDITOR-137: the bar of a peek view works whether the view has the keyboard or not, which it has afterwards, in an editor of one pane
/// and in a split one, in both places of the bar.
#[test]
fn thumb_when_it_is_that_of_a_peek_view_should_scroll_the_editor_inside() {
    for (is_split, has_keyboard) in [(false, true), (false, false), (true, true), (true, false)] {
        for place in PLACES {
            // Arrange
            let mut shell = wide_peek_shell(is_split, has_keyboard).expect("the window can be set up");
            shell.fixture.choose_setting(LOCATION, json!(place));
            shell.draw();
            let (view, track, first) = (bounds(&mut shell, "editor-embedded"), bounds(&mut shell, TRACK), bounds(&mut shell, THUMB));
            let keyboard_before = peek(&shell.fixture)["hasKeyboard"].clone();

            // Act
            drag(&mut shell, first.center(), &[beside(first.center(), 30.0), point(first.center().x + px(60.0), view.top() - px(40.0))], true);
            let dragged = bounds(&mut shell, THUMB);
            shell.window.simulate_click(point(track.right() - px(2.0), track.center().y), Modifiers::none());
            shell.draw();
            let paged = bounds(&mut shell, THUMB);

            // Assert
            let case = format!("split: {is_split}, keyboard in the view: {has_keyboard}, {place}");
            assert_eq!(keyboard_before, json!(has_keyboard), "{case}");
            assert!(view.contains(&track.center()) && track.contains(&first.center()), "{case}: the bar is in the view: {track:?} in {view:?}");
            assert!(is_near(dragged.left(), first.left() + px(60.0)), "{case}: dragged: {dragged:?}, before {first:?}");
            assert!(paged.left() > dragged.left() + px(10.0), "{case}: pressed beside the thumb: {paged:?} after {dragged:?}");
            assert_eq!(peek(&shell.fixture)["hasKeyboard"], json!(true), "{case}: a press in the view gives it the keyboard");
            assert_eq!(shell.fixture.selection(), (12, 12), "{case}: the caret of the document stays");
        }
    }
}

/// Covers PEEK-005 and EDITOR-040: Shift with the wheel over a peek view scrolls the editor inside to the side.
#[test]
fn wheel_when_shift_is_held_over_a_peek_view_should_scroll_the_editor_inside_to_the_side() {
    // Arrange
    let mut shell = wide_peek_shell(false, false).expect("the window can be set up");
    let (view, before) = (bounds(&mut shell, "editor-embedded"), bounds(&mut shell, THUMB));

    // Act
    let delta = ScrollDelta::Lines(point(0.0, -3.0));
    shell.window.simulate_event(ScrollEvent { position: view.center(), delta, modifiers: Modifiers::shift(), ..ScrollEvent::default() });
    shell.draw();

    // Assert
    assert!(bounds(&mut shell, THUMB).left() > before.left(), "the thumb went to the right");
    assert_eq!(first_line_inside(&shell), Some(2), "the lines in view stay");
}

/// Covers PEEK-005 and EDITOR-036: the vertical scroll bar of a peek view follows a drag and pages toward a press, in an editor of one pane and in a split
/// one, with the keyboard in the view and in the document.
#[test]
fn vertical_scroll_bar_when_it_is_that_of_a_peek_view_should_scroll_the_editor_inside() {
    for (is_split, has_keyboard) in [(false, true), (false, false), (true, false)] {
        // Arrange
        let mut shell = wide_peek_shell(is_split, has_keyboard).expect("the window can be set up");
        shell.window.simulate_resize(size(px(1_600.0), px(1_400.0)));
        shell.draw();
        let view = bounds(&mut shell, "editor-embedded");
        let near_the_top = point(view.right() - px(10.0), bounds(&mut shell, "editor-scroll-arrow-up").bottom() + px(10.0));

        // Act
        drag(&mut shell, near_the_top, &[point(near_the_top.x - px(400.0), near_the_top.y + px(100.0))], true);
        let dragged = first_line_inside(&shell);
        shell.window.simulate_click(near_the_top, Modifiers::none());
        shell.draw();
        let paged = first_line_inside(&shell);

        // Assert
        let case = format!("split: {is_split}, keyboard in the view: {has_keyboard}");
        assert!(dragged.is_some_and(|line| line > 30), "{case}: dragged down to {dragged:?}");
        assert!(paged < dragged, "{case}: paged up to {paged:?} from {dragged:?}");
    }
}
