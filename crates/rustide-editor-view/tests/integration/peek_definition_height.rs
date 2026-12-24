//! Integration tests for changing the height of the peek view, by command and by dragging its bottom edge (PEEK-027).

use std::sync::Arc;

use gpui::{Modifiers, MouseButton, Pixels, Point, point, px};
use rustide_commands::CommandOutcome;
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    peek_definition::{DEEPER, location, peek, peeking_fixture_on, peeking_shell_on},
    split_editor::{bounds, drag},
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// The command that sets the height.
const SET_HEIGHT: &str = "editor.peek-set-height";

/// The peek view.
const VIEW: &str = "editor-embedded";

/// Its bottom edge, where it can be grabbed.
const EDGE: &str = "editor-embedded-edge";

/// Opens a window on a document longer than it, with a peek view below its first line. The file of the definition is longer and wider than the view.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
fn peeked_shell() -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let (mut shell, service, _target) = peeking_shell_on(&format!("class Use {{ Target target; }}\n{}", numbered_lines(200)))?;
    let text = format!("// first\n// second\nclass Target {{\n    Deeper deeper;\n}}\n// {}\n{}", "x".repeat(600), numbered_lines(100));
    let target = shell.fixture.file("Large.cs", text)?;
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 3, 7, 13)]);
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    Ok((shell, service))
}

/// Returns how many rows the peek view takes, as the state tells it.
fn rows(shell: &SurfaceShell) -> u64 {
    peek(&shell.fixture).get("rows").and_then(Value::as_u64).unwrap_or_default()
}

/// Returns how high a row is without zoom.
fn row_height() -> f32 {
    Theme::dark().metrics.editor_line_height.get()
}

/// Returns `place` moved down by `count` rows.
fn rows_below(place: Point<Pixels>, count: f32) -> Point<Pixels> {
    point(place.x, place.y + px(count * row_height()))
}

/// Returns whether two lengths are the same, but for rounding to pixels.
fn is_near(first: Pixels, second: Pixels) -> bool {
    f32::from(first - second).abs() <= 1.0
}

/// Covers PEEK-027 and PEEK-016: the command gives the view the height, the state tells it, and the view is drawn that high with its editor.
#[test]
fn peek_set_height_when_a_view_is_open_should_make_it_that_many_rows_high() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    let (view_before, bar_before) = (bounds(&mut shell, VIEW), bounds(&mut shell, "editor-horizontal-scroll-bar"));

    for wanted in [12_u16, 30] {
        // Act
        let outcome = shell.fixture.run(SET_HEIGHT, &[("rows", &wanted.to_string())]);
        shell.draw();

        // Assert
        let (view, bar) = (bounds(&mut shell, VIEW), bounds(&mut shell, "editor-horizontal-scroll-bar"));
        assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
        assert_eq!(rows(&shell), u64::from(wanted));
        assert!(is_near(view.top(), view_before.top()), "the view stays below its line: {view:?}");
        assert!(is_near(view.size.height, px(f32::from(wanted) * row_height())), "{wanted} rows: {view:?}");
        assert!(is_near(view.bottom() - bar.bottom(), view_before.bottom() - bar_before.bottom()), "the bars stay at the bottom: {bar:?} in {view:?}");
    }
}

/// Covers PEEK-027: a height beyond the limits becomes the nearest one. The least shows three rows of text, and the greatest is what the document shows.
#[test]
fn peek_set_height_when_the_height_is_beyond_a_limit_should_take_the_limit() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    shell.run("editor.peek-close", &[]);
    let document_height = bounds(&mut shell, "editor-text-area").size.height;
    shell.run("edit.peek-definition", &[]);

    // Act
    shell.run(SET_HEIGHT, &[("rows", "0")]);
    let least = (rows(&shell), bounds(&mut shell, VIEW), bounds(&mut shell, "editor-text-area"));
    shell.run(SET_HEIGHT, &[("rows", "1")]);
    let one = rows(&shell);
    shell.run(SET_HEIGHT, &[("rows", "1000000")]);
    let greatest = bounds(&mut shell, VIEW).size.height;

    // Assert
    assert!(least.1.contains(&least.2.center()), "the text area is that of the editor inside: {least:?}");
    let text_rows = f32::from(least.2.size.height) / row_height();
    assert!((3.0..4.0).contains(&text_rows), "the least height leaves three rows of text: {text_rows}");
    assert_eq!(one, least.0);
    assert!(greatest <= document_height && greatest > document_height - px(row_height()), "{greatest:?} of {document_height:?}");
}

/// Covers PEEK-027: without a number of rows, or without a view, the command fails with a message and changes nothing.
#[test]
fn peek_set_height_when_it_has_no_number_or_no_view_should_fail_and_change_nothing() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    let before = peek(&shell.fixture);
    let cases: [&[(&str, &str)]; 6] =
        [&[], &[("rows", "")], &[("rows", "many")], &[("rows", "-3")], &[("rows", "12.5")], &[("rows", "99999999999999999999999999")]];

    for arguments in cases {
        // Act
        let outcome = shell.fixture.run(SET_HEIGHT, arguments);
        shell.draw();

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("rows")), "{arguments:?}: {outcome:?}");
        assert_eq!(peek(&shell.fixture), before, "{arguments:?}");
    }
    shell.run("editor.peek-close", &[]);
    let without_view = shell.fixture.run(SET_HEIGHT, &[("rows", "12")]);
    assert!(matches!(without_view, CommandOutcome::Failed { .. }), "{without_view:?}");
    assert_eq!(peek(&shell.fixture), Value::Null);
}

/// Covers PEEK-027: an editor that was never drawn has a view whose height can be set, within the limits that it has then.
#[test]
fn peek_set_height_when_the_document_was_never_drawn_should_keep_to_limits() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    fixture.run("edit.peek-definition", &[]);
    fixture.settle();
    let set = |wanted: &str| {
        fixture.run(SET_HEIGHT, &[("rows", wanted)]);
        peek(&fixture)["rows"].as_u64().unwrap_or_default()
    };

    // Act
    let (least, between, greatest) = (set("0"), set("15"), set("1000000"));

    // Assert
    assert_eq!(between, 15);
    assert!(least > 3 && least < between && greatest > between && greatest < 1_000, "{least} and {greatest}");
}

/// Covers PEEK-027 and PEEK-004: the bottom edge follows the pointer in whole rows, wherever the pointer goes, and stays where it is released. Neither the
/// keyboard nor a caret moves.
#[test]
fn bottom_edge_when_dragged_should_follow_the_pointer_and_stay_after_the_release() {
    for has_keyboard in [true, false] {
        // Arrange
        let (mut shell, _service) = peeked_shell().expect("the window can be set up");
        if !has_keyboard {
            shell.run("editor.peek-switch-focus", &[]);
        }
        let (view, edge, before) = (bounds(&mut shell, VIEW), bounds(&mut shell, EDGE).center(), peek(&shell.fixture));
        let rows_before = rows(&shell);

        // Act
        drag(&mut shell, edge, &[], false);
        let pressed = rows(&shell);
        shell.window.simulate_mouse_move(rows_below(edge, 0.3), Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        let moved_little = rows(&shell);
        let beside_the_view = point(px(5.0), rows_below(edge, 6.0).y);
        shell.window.simulate_mouse_move(beside_the_view, Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        let lower = (rows(&shell), bounds(&mut shell, VIEW));
        shell.window.simulate_mouse_move(rows_below(edge, -5.0), Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        shell.window.simulate_mouse_up(rows_below(edge, -5.0), MouseButton::Left, Modifiers::none());
        shell.draw();
        let released = (rows(&shell), bounds(&mut shell, VIEW));
        shell.window.simulate_mouse_move(rows_below(edge, 3.0), None, Modifiers::none());
        shell.draw();

        // Assert
        let case = format!("keyboard in the view: {has_keyboard}");
        assert_eq!((pressed, moved_little), (rows_before, rows_before), "{case}: whole rows only");
        assert_eq!(lower.0, rows_before + 6, "{case}");
        assert!(is_near(lower.1.bottom(), rows_below(view.bottom_right(), 6.0).y), "{case}: {:?}, before {view:?}", lower.1);
        assert_eq!(released.0, rows_before - 5, "{case}");
        assert!(is_near(released.1.top(), view.top()), "{case}: {:?}, before {view:?}", released.1);
        assert_eq!(rows(&shell), released.0, "{case}: after the release the pointer moves nothing");
        let after = peek(&shell.fixture);
        assert_eq!((&after["hasKeyboard"], &after["editor"]["caret"]), (&before["hasKeyboard"], &before["editor"]["caret"]), "{case}");
        assert_eq!(after["hasKeyboard"], json!(has_keyboard), "{case}");
        assert_eq!(shell.fixture.selection(), (12, 12), "{case}: the caret of the document stays");
    }
}

/// Covers PEEK-027: a drag beyond a limit stops there, and goes on where the pointer comes back to the edge.
#[test]
fn bottom_edge_when_dragged_beyond_a_limit_should_stop_there_until_the_pointer_is_back() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    let (edge, rows_before) = (bounds(&mut shell, EDGE).center(), rows(&shell));
    shell.run(SET_HEIGHT, &[("rows", "0")]);
    let least = rows(&shell);
    shell.run(SET_HEIGHT, &[("rows", "1000000")]);
    let greatest = rows(&shell);
    shell.run(SET_HEIGHT, &[("rows", &rows_before.to_string())]);

    // Act
    drag(&mut shell, edge, &[rows_below(edge, -500.0)], false);
    let at_least = rows(&shell);
    shell.window.simulate_mouse_move(rows_below(edge, 500.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    let at_most = rows(&shell);
    shell.window.simulate_mouse_move(rows_below(edge, 1.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();

    // Assert
    assert!(least < rows_before && rows_before < greatest, "{least}, {rows_before}, {greatest}");
    assert_eq!((at_least, at_most), (least, greatest));
    assert_eq!(rows(&shell), rows_before + 1, "the edge is under the pointer again");
}

/// Covers PEEK-027 and DOCK-059: Esc ends a drag as a release does, and does not close the view.
#[test]
fn bottom_edge_when_escape_is_pressed_during_a_drag_should_stay_where_it_is() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    let (edge, rows_before) = (bounds(&mut shell, EDGE).center(), rows(&shell));
    drag(&mut shell, edge, &[rows_below(edge, 4.0)], false);

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    shell.window.simulate_mouse_move(rows_below(edge, 9.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(rows(&shell), rows_before + 4);
}

/// Covers PEEK-027: when the button was released where the window did not hear of it, the next move of the pointer ends the drag.
#[test]
fn bottom_edge_when_the_release_was_not_heard_should_not_follow_the_pointer() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    let (edge, rows_before) = (bounds(&mut shell, EDGE).center(), rows(&shell));
    drag(&mut shell, edge, &[rows_below(edge, 2.0)], false);

    // Act
    shell.window.simulate_mouse_move(rows_below(edge, 7.0), None, Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_move(rows_below(edge, 8.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(rows(&shell), rows_before + 2);
}

/// Covers PEEK-027 and PEEK-005: the place to grab is at the bottom of the view over its whole width, and leaves the horizontal scroll bar's thumb free.
#[test]
fn bottom_edge_when_drawn_should_lie_below_the_thumb_of_the_horizontal_scroll_bar() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");

    for place in ["in-bottom-bar", "above-bottom-bar"] {
        // Act
        shell.fixture.choose_setting("editor.horizontal-scroll-bar-location", json!(place));
        shell.draw();
        let (view, edge) = (bounds(&mut shell, VIEW), bounds(&mut shell, EDGE));

        // Assert
        let thumb = bounds(&mut shell, "editor-horizontal-scroll-thumb");
        assert!(is_near(edge.bottom(), view.bottom()) && is_near(edge.size.width, view.size.width), "{place}: {edge:?} in {view:?}");
        assert!(edge.size.height >= px(3.0), "{place}: high enough to grab: {edge:?}");
        assert!(view.contains(&thumb.center()) && thumb.bottom() <= edge.top(), "{place}: {thumb:?} above {edge:?}");
    }
}

/// Covers PEEK-027 and PEEK-010: the height stays with the open view, whatever it shows, and a new view starts at the usual height.
#[test]
fn height_when_changed_should_stay_with_the_view_and_not_go_to_the_next_one() {
    // Arrange
    let (mut shell, service) = peeked_shell().expect("the window can be set up");
    let (usual, document) = (rows(&shell), shell.fixture.active_path().expect("a document is open"));
    let deeper = shell.fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    shell.run(SET_HEIGHT, &[("rows", "13")]);

    // Act
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    shell.run("editor.set-selection", &[("anchor", "44"), ("head", "44")]);
    shell.run("edit.peek-definition", &[]);
    let (peeked_inside, entries) = (rows(&shell), peek(&shell.fixture)["entries"].as_array().map(Vec::len));
    shell.run("editor.peek-previous", &[]);
    let previous = rows(&shell);
    shell.fixture.open("Else.txt", "else\n").expect("the file can be opened");
    shell.draw();
    shell.run("file.open-file", &[("path", &document)]);
    let shown_again = rows(&shell);
    shell.run("editor.peek-close", &[]);
    shell.run("edit.peek-definition", &[]);
    let opened_again = rows(&shell);
    shell.run(SET_HEIGHT, &[("rows", "13")]);
    shell.run("editor.peek-switch-focus", &[]);
    shell.run("edit.peek-definition", &[]);

    // Assert
    assert_ne!(usual, 13);
    assert_eq!(entries, Some(2), "peeked from inside the view");
    assert_eq!((peeked_inside, previous, shown_again), (13, 13, 13));
    assert_eq!((opened_again, rows(&shell)), (usual, usual), "a new view, after closing the old one and in place of it");
}

/// Covers PEEK-027 and PEEK-004: when the document is zoomed, the view stays as high as it was made, in as many rows as that takes, and the edge still follows
/// the pointer.
#[test]
fn height_when_the_document_is_zoomed_should_stay_the_same_length() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    shell.run(SET_HEIGHT, &[("rows", "20")]);
    let before = bounds(&mut shell, VIEW).size.height;
    shell.run("editor.peek-switch-focus", &[]);

    // Act
    shell.run("editor.set-zoom", &[("percent", "200")]);
    let (zoomed, zoomed_rows) = (bounds(&mut shell, VIEW), rows(&shell));
    let edge = bounds(&mut shell, EDGE).center();
    drag(&mut shell, edge, &[rows_below(edge, 4.0)], true);
    let dragged = rows(&shell);
    shell.run("editor.set-zoom", &[("percent", "100")]);

    // Assert
    assert_eq!(zoomed_rows, 10, "a row is twice as high");
    assert!(is_near(zoomed.size.height, before), "{zoomed:?}, before {before:?}");
    assert_eq!(dragged, 12);
    assert_eq!(rows(&shell), 24, "the length that it was dragged to");
}

/// Covers PEEK-027, PEEK-021 and PEEK-022: in a split editor the empty room of the other pane follows, its edge cannot be dragged, and the edge of the view
/// works whichever pane has the focus.
#[test]
fn bottom_edge_when_the_editor_is_split_should_change_both_panes_from_the_view_alone() {
    for is_other_focused in [false, true] {
        // Arrange
        let (mut shell, _service) = peeked_shell().expect("the window can be set up");
        shell.run("window.split-editor", &[("share", "0.4")]);
        shell.run("editor.peek-set-height", &[("rows", "12")]);
        if is_other_focused {
            shell.run("window.next-split-pane", &[]);
        }
        let (edge, room) = (bounds(&mut shell, EDGE).center(), bounds(&mut shell, "editor-embedded-room"));

        // Act
        let edge_of_room = point(room.center().x, room.bottom() - px(1.0));
        drag(&mut shell, edge_of_room, &[rows_below(edge_of_room, 2.0)], true);
        let after_room = rows(&shell);
        // The press in the room gave the other pane the focus.
        if !is_other_focused {
            shell.run("window.next-split-pane", &[]);
        }
        drag(&mut shell, edge, &[rows_below(edge, -2.0)], true);

        // Assert
        let case = format!("the other pane has the focus: {is_other_focused}");
        let (view, other) = (bounds(&mut shell, VIEW), bounds(&mut shell, "editor-embedded-room"));
        assert!(room.size.height > px(0.0), "{case}: {room:?}");
        assert_eq!((after_room, rows(&shell)), (12, 10), "{case}");
        assert!(is_near(view.size.height, px(10.0 * row_height())) && is_near(other.size.height, view.size.height), "{case}: {view:?} and {other:?}");
        assert_eq!(peek(&shell.fixture)["pane"], json!("lower"), "{case}: the view stays in its pane");
    }
}

/// Covers PEEK-027 and SPLIT-022: the limits are those of the pane of the view at its zoom, whichever pane has the focus.
#[test]
fn peek_set_height_when_the_editor_is_split_should_keep_to_the_pane_of_the_view() {
    // Arrange
    let (mut shell, _service) = peeked_shell().expect("the window can be set up");
    shell.run("window.split-editor", &[("share", "0.7")]);
    shell.run(SET_HEIGHT, &[("rows", "1000000")]);
    let with_focus = rows(&shell);

    // Act
    shell.run("window.next-split-pane", &[]);
    shell.run("editor.set-zoom", &[("percent", "50")]);
    shell.run(SET_HEIGHT, &[("rows", "1000000")]);

    // Assert
    let lower = bounds(&mut shell, "editor-pane-lower");
    assert_eq!(rows(&shell), with_focus);
    assert!(bounds(&mut shell, VIEW).size.height < lower.size.height, "no higher than its pane: {lower:?}");
}
