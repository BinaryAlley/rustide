//! Integration tests for dragging selected text with the mouse (specs/editor/text-drag.md): the press, the drag and what ends it, the drop, the panes of a
//! split editor, the peek view and the setting.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{
    AppContext as _, Bounds, Context, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollDelta, ScrollEvent,
    Styled as _, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use rustide_theme::ThemeColors;
use rustide_user_interface::text_drop_area;
use serde_json::{Value, json};

use crate::{
    peek_definition::{peek, peeking_shell_on},
    sticky_scroll::{code, number_at, scroll_down, shell_with_code, shell_with_placeholders},
    text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill, numbered_lines, place_of, surface_of},
};

/// The setting that switches dragging.
const SETTING: &str = "editor.drag-and-drop-text-editing";

/// The caret that shows where the text would go.
const DROP_CARET: &str = "editor-drop-caret";

/// The box with a plus beside the pointer while text is copied.
const COPY_BADGE: &str = "editor-drag-copy-badge";

/// The text of most tests, of which [`shell_with_selection`] selects "two " (4 to 8).
const TEXT: &str = "one two three\nfour five\n";

/// A document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// Opens [`TEXT`] in a window with "two " selected.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn shell_with_selection() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Text.txt", TEXT)?;
    select(&mut shell, 4..8);
    Ok(shell)
}

/// Selects `range` in the text that has the keyboard, the caret at its end.
fn select(shell: &mut SurfaceShell, range: Range<usize>) {
    shell.run("editor.set-selection", &[("anchor", &range.start.to_string()), ("head", &range.end.to_string())]);
}

/// Returns the place in the window where the character at `offset` begins, a little inside it.
fn beginning_of(shell: &mut SurfaceShell, offset: usize) -> Point<Pixels> {
    let center = place_of(shell, offset..offset + 1);
    point(center.x - px(2.5), center.y)
}

/// Presses the left button at `position` with `modifiers`.
fn press(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_mouse_down(position, MouseButton::Left, modifiers);
    shell.draw();
}

/// Moves the pointer to `position` with the left button held.
fn move_to(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_mouse_move(position, Some(MouseButton::Left), modifiers);
    shell.draw();
}

/// Releases the left button at `position`.
fn release(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_mouse_up(position, MouseButton::Left, modifiers);
    shell.draw();
}

/// Takes the text at `from` to `to` and lets it go there.
fn drag(shell: &mut SurfaceShell, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
    press(shell, from, Modifiers::none());
    move_to(shell, to, modifiers);
    release(shell, to, modifiers);
}

/// Returns the state of the drag in the active document.
fn dragged(shell: &SurfaceShell) -> Value {
    shell.fixture.state().get("textDrag").cloned().unwrap_or_else(|| json!("missing"))
}

/// Returns where the element `selector` is drawn, if it is.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Option<Bounds<Pixels>> {
    shell.window.debug_bounds(selector)
}

/// Returns the color of a selection.
fn selection_fill(colors: &ThemeColors) -> rustide_theme::ThemeColor {
    colors.selection_fill
}

/// Covers TEXTDRAG-001, TEXTDRAG-010, TEXTDRAG-012, TEXTDRAG-021 and TEXTDRAG-044: the drag shows where the text would go and changes nothing before the button
/// is let go; then the text is there, selected.
#[test]
fn drag_when_selected_text_is_taken_to_another_place_should_move_it_there_on_release() {
    // Arrange
    let mut shell = shell_with_selection().expect("the window can be set up");
    let (from, to) = (place_of(&mut shell, 5..6), beginning_of(&mut shell, 19));

    // Act
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, to, Modifiers::none());
    let during = (shell.fixture.text(), shell.fixture.selection(), dragged(&shell));
    let caret = bounds(&mut shell, DROP_CARET);
    let badge = bounds(&mut shell, COPY_BADGE);
    release(&mut shell, to, Modifiers::none());

    // Assert
    let state = json!({ "source": "document", "isCopy": false, "place": { "pane": null, "offset": 19 } });
    assert_eq!(during, (TEXT.to_owned(), (4, 8), state));
    let caret = caret.expect("the drop caret is drawn");
    assert!(caret.left() <= to.x && to.x - caret.left() < px(8.0) && caret.top() <= to.y && caret.bottom() >= to.y, "{caret:?} is at {to:?}");
    assert!(badge.is_none(), "nothing is copied");
    assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), ("one three\nfour two five\n", (15, 19)));
    assert_eq!((dragged(&shell), bounds(&mut shell, DROP_CARET)), (Value::Null, None));
}

/// Covers TEXTDRAG-011: Ctrl copies, and what counts is whether it is held when the button is let go; the box with the plus follows the key at once.
#[test]
fn drag_when_ctrl_is_held_at_the_release_should_copy_the_text() {
    // Arrange
    let mut shell = shell_with_selection().expect("the window can be set up");
    let (from, to) = (place_of(&mut shell, 5..6), beginning_of(&mut shell, 19));
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, to, Modifiers::none());

    // Act
    shell.window.simulate_modifiers_change(Modifiers::control());
    shell.draw();
    let with_key = (bounds(&mut shell, COPY_BADGE).is_some(), dragged(&shell)["isCopy"].clone());
    shell.window.simulate_modifiers_change(Modifiers::none());
    shell.draw();
    let without_key = (bounds(&mut shell, COPY_BADGE).is_some(), dragged(&shell)["isCopy"].clone());
    release(&mut shell, to, Modifiers::control());

    // Assert
    assert_eq!((with_key, without_key), ((true, json!(true)), (false, json!(false))));
    assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), ("one two three\nfour two five\n", (19, 23)));
}

/// Covers TEXTDRAG-001 and TEXTDRAG-002: a press that does not move, or hardly, leaves the selection until the button is let go, and puts the caret there then.
#[test]
fn press_when_it_is_released_without_a_move_should_put_the_caret_there_on_release() {
    for distance in [0.0, 2.0] {
        // Arrange
        let mut shell = shell_with_selection().expect("the window can be set up");
        let at = beginning_of(&mut shell, 6);
        let released_at = point(at.x + px(distance), at.y);

        // Act
        press(&mut shell, at, Modifiers::none());
        move_to(&mut shell, released_at, Modifiers::none());
        let pressed = (shell.fixture.selection(), dragged(&shell));
        release(&mut shell, released_at, Modifiers::none());

        // Assert
        assert_eq!(pressed, ((4, 8), Value::Null), "distance: {distance}");
        assert_eq!((shell.fixture.selection(), shell.fixture.text().as_str()), ((6, 6), TEXT), "distance: {distance}");
    }
}

/// Covers TEXTDRAG-002: with the key of Go To Definition, a click on selected text goes to the definition when the button is let go.
#[test]
fn press_when_the_key_of_go_to_definition_is_held_should_go_there_on_release() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    select(&mut shell, 12..18);
    let at = place_of(&mut shell, 14..15);

    // Act
    press(&mut shell, at, Modifiers::control());
    let pressed = shell.fixture.active_path().unwrap_or_default();
    release(&mut shell, at, Modifiers::control());
    shell.fixture.settle();

    // Assert
    let released = shell.fixture.active_path().unwrap_or_default();
    assert!(pressed.ends_with("Use.cs") && released.ends_with("Target.cs"), "{pressed}, then {released}");
}

/// Covers TEXTDRAG-003 and TEXTDRAG-043: presses beside the selection, with Shift, and every press with the setting off select as without this feature.
#[test]
fn press_when_it_does_not_take_the_text_should_select_as_before() {
    let cases = [
        ("beside the selection", true, 9, Modifiers::none(), (9, 19)),
        ("with Shift", true, 6, Modifiers::shift(), (4, 19)),
        ("with the setting off", false, 6, Modifiers::none(), (6, 19)),
    ];
    for (case, is_on, pressed, modifiers, expected) in cases {
        // Arrange
        let mut shell = shell_with_selection().expect("the window can be set up");
        shell.fixture.choose_setting(SETTING, json!(is_on));
        let (from, to) = (beginning_of(&mut shell, pressed), beginning_of(&mut shell, 19));

        // Act
        press(&mut shell, from, modifiers);
        move_to(&mut shell, to, modifiers);
        let state = dragged(&shell);
        release(&mut shell, to, modifiers);

        // Assert
        assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection(), state), (TEXT, expected, Value::Null), "case: {case}");
    }
}

/// Covers TEXTDRAG-003: a double click in a selected word selects the word, and does not take the text.
#[test]
fn press_when_it_is_the_second_of_a_double_click_should_select_the_word() {
    // Arrange
    let mut shell = shell_with_selection().expect("the window can be set up");
    let at = place_of(&mut shell, 5..6);

    // Act
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::none(), click_count: 2, first_mouse: false });
    shell.draw();

    // Assert
    assert_eq!((shell.fixture.selection(), dragged(&shell)), ((4, 7), Value::Null));
}

/// Covers TEXTDRAG-014, TEXTDRAG-022 and TEXTDRAG-043: what gives a drag up leaves the text and the selection as they were.
#[test]
fn drag_when_it_is_given_up_should_change_nothing() {
    /// What ends the drag, with the place of the release.
    type End = fn(&mut SurfaceShell, Point<Pixels>);
    let cases: [(&str, End); 4] = [
        ("Esc", |shell, _| shell.window.simulate_keystrokes("escape")),
        ("the setting", |shell, _| shell.fixture.choose_setting(SETTING, json!(false))),
        ("a release in the selection", |shell, _| {
            let inside = place_of(shell, 6..7);
            move_to(shell, inside, Modifiers::none());
            assert_eq!(dragged(shell)["place"], Value::Null, "nothing is dropped there");
            release(shell, inside, Modifiers::none());
        }),
        ("a release outside the text", |shell, _| {
            let outside = point(px(1.0), px(1.0));
            move_to(shell, outside, Modifiers::none());
            assert_eq!(dragged(shell)["place"], Value::Null, "nothing is dropped there");
            release(shell, outside, Modifiers::none());
        }),
    ];
    for (case, end) in cases {
        // Arrange
        let mut shell = shell_with_selection().expect("the window can be set up");
        let (from, to) = (place_of(&mut shell, 5..6), beginning_of(&mut shell, 19));
        press(&mut shell, from, Modifiers::none());
        move_to(&mut shell, to, Modifiers::none());

        // Act
        end(&mut shell, to);
        shell.draw();
        let state = dragged(&shell);
        release(&mut shell, to, Modifiers::none());

        // Assert
        assert_eq!((state, bounds(&mut shell, DROP_CARET)), (Value::Null, None), "case: {case}");
        assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), (TEXT, (4, 8)), "case: {case}");
    }
}

/// The text of the document that [`shell_with_two_documents`] opens behind the other one, with a caret at its beginning.
const BEHIND: &str = "alpha beta\ngamma\n";

/// The tab of that document.
const TAB_BEHIND: &str = "document-tab-Behind.txt";

/// Opens [`BEHIND`] and, in front of it, [`TEXT`] with "two " selected.
///
/// # Errors
///
/// Returns why the window or a file could not be opened.
fn shell_with_two_documents() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Behind.txt", BEHIND)?;
    shell.fixture.open("Text.txt", TEXT)?;
    shell.surface = surface_of(&shell.fixture)?;
    shell.draw();
    select(&mut shell, 4..8);
    Ok(shell)
}

/// Takes the selected text over the tab `tab` with the button held, and returns where the pointer is then. The shell has the surface of the document that is in
/// front from then on.
///
/// # Panics
///
/// Panics when that document shows no text, which makes the test fail.
#[expect(clippy::expect_used, reason = "a drag that reaches no text must fail the test")]
fn drag_over_tab(shell: &mut SurfaceShell, from: Point<Pixels>, tab: &'static str) -> Point<Pixels> {
    press(shell, from, Modifiers::none());
    let over = bounds(shell, tab).map_or_default(|drawn| drawn.center());
    move_to(shell, over, Modifiers::none());
    shell.surface = surface_of(&shell.fixture).expect("the document in front shows its text");
    over
}

/// Returns the file name of the document in front.
fn document_in_front(shell: &SurfaceShell) -> String {
    let path = shell.fixture.active_path().unwrap_or_default();
    path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned()
}

/// Returns the text of the document `name` once it is in front.
fn text_in(shell: &mut SurfaceShell, name: &str) -> String {
    let path = shell.fixture.active_path().unwrap_or_default().replace(&document_in_front(shell), name);
    shell.run("window.activate-document", &[("path", &path)]);
    shell.fixture.text()
}

/// Covers TEXTDRAG-034, TEXTDRAG-010 and TEXTDRAG-044: over the tab of another document that document comes to the front at once, and shows where the text
/// would go while its own caret stays; letting go moves the text there, selected, and takes it out of the first one. With Ctrl held it stays there too.
#[test]
fn drag_when_the_pointer_comes_over_the_tab_of_another_document_should_go_on_in_that_document() {
    for (modifiers, is_copy, left) in [(Modifiers::none(), false, "one three\nfour five\n"), (Modifiers::control(), true, TEXT)] {
        // Arrange
        let mut shell = shell_with_two_documents().expect("the window can be set up");
        let from = place_of(&mut shell, 5..6);

        // Act
        drag_over_tab(&mut shell, from, TAB_BEHIND);
        let reached = (document_in_front(&shell), dragged(&shell)["source"].clone());
        let to = beginning_of(&mut shell, 6);
        move_to(&mut shell, to, modifiers);
        let during = (shell.fixture.text(), shell.fixture.selection(), dragged(&shell), bounds(&mut shell, DROP_CARET).is_some());
        release(&mut shell, to, modifiers);

        // Assert
        let state = json!({ "source": "otherDocument", "isCopy": is_copy, "place": { "pane": null, "offset": 6 } });
        assert_eq!(reached, ("Behind.txt".to_owned(), json!("otherDocument")), "copy: {is_copy}");
        assert_eq!(during, (BEHIND.to_owned(), (0, 0), state, true), "copy: {is_copy}");
        assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), ("alpha two beta\ngamma\n", (6, 10)), "copy: {is_copy}");
        assert_eq!(dragged(&shell), Value::Null, "copy: {is_copy}");
        assert_eq!(text_in(&mut shell, "Text.txt"), left, "copy: {is_copy}");
    }
}

/// Covers TEXTDRAG-034: Esc, and letting go over the tab, move nothing, and the document that was reached stays in front.
#[test]
fn drag_when_it_is_given_up_in_another_document_should_change_neither_text_and_stay_there() {
    for is_escape in [true, false] {
        // Arrange
        let mut shell = shell_with_two_documents().expect("the window can be set up");
        let from = place_of(&mut shell, 5..6);
        let over = drag_over_tab(&mut shell, from, TAB_BEHIND);

        // Act
        if is_escape {
            shell.window.simulate_keystrokes("escape");
            shell.draw();
        }
        release(&mut shell, over, Modifiers::none());

        // Assert
        assert_eq!((document_in_front(&shell).as_str(), dragged(&shell)), ("Behind.txt", Value::Null), "Esc: {is_escape}");
        assert_eq!(shell.fixture.text(), BEHIND, "Esc: {is_escape}");
        assert_eq!(text_in(&mut shell, "Text.txt"), TEXT, "Esc: {is_escape}");
    }
}

/// Covers TEXTDRAG-034 and TEXTDRAG-022: over the tab of its own document the text comes back, and is dropped there as if it had never left.
#[test]
fn drag_when_the_pointer_comes_back_over_the_first_tab_should_go_on_as_a_drag_of_that_document() {
    // Arrange
    let mut shell = shell_with_two_documents().expect("the window can be set up");
    let (from, to) = (place_of(&mut shell, 5..6), beginning_of(&mut shell, 19));
    drag_over_tab(&mut shell, from, TAB_BEHIND);
    let back = bounds(&mut shell, "document-tab-Text.txt").expect("the tab is drawn").center();

    // Act
    move_to(&mut shell, back, Modifiers::none());
    let source = dragged(&shell)["source"].clone();
    move_to(&mut shell, to, Modifiers::none());
    release(&mut shell, to, Modifiers::none());

    // Assert
    assert_eq!((document_in_front(&shell).as_str(), source), ("Text.txt", json!("document")));
    assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), ("one three\nfour two five\n", (15, 19)));
    assert_eq!(text_in(&mut shell, "Behind.txt"), BEHIND);
}

/// Covers TEXTDRAG-034 and TEXTDRAG-014: a change of the text that is dragged from ends the drag, also while another document is in front.
#[test]
fn drag_when_the_first_text_changes_meanwhile_should_end_in_the_other_document() {
    // Arrange
    let mut shell = shell_with_two_documents().expect("the window can be set up");
    let first = shell.fixture.active_path().expect("a document is open");
    let from = place_of(&mut shell, 5..6);
    drag_over_tab(&mut shell, from, TAB_BEHIND);
    let to = beginning_of(&mut shell, 6);
    move_to(&mut shell, to, Modifiers::none());
    let during = dragged(&shell)["source"].clone();

    // Act
    shell.run("editor.set-selection", &[("path", &first), ("anchor", "0"), ("head", "3")]);
    release(&mut shell, to, Modifiers::none());

    // Assert
    assert_eq!((during, dragged(&shell)), (json!("otherDocument"), Value::Null));
    assert_eq!(shell.fixture.text(), BEHIND);
}

/// Covers TEXTDRAG-014: when something else changes the text, the places that the drag knows are of another text.
#[test]
fn drag_when_the_text_changes_meanwhile_should_give_up() {
    // Arrange
    let mut shell = shell_with_selection().expect("the window can be set up");
    let (from, to) = (place_of(&mut shell, 5..6), beginning_of(&mut shell, 19));
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, to, Modifiers::none());

    // Act
    shell.fixture.run("editor.insert-text", &[("text", "x")]);
    let state = dragged(&shell);
    release(&mut shell, to, Modifiers::none());

    // Assert
    assert_eq!((state, shell.fixture.text().as_str()), (Value::Null, "one xthree\nfour five\n"));
}

/// Covers TEXTDRAG-012: the margins count as the beginning of the row, and the empty room below the text as the last line.
#[test]
fn drag_when_the_pointer_is_beside_the_text_should_drop_at_the_nearest_place() {
    for (case, expected) in [("the margin", "one three\ntwo four five\n"), ("below the last line", "one three\nfour five\ntwo ")] {
        // Arrange
        let mut shell = shell_with_selection().expect("the window can be set up");
        let (from, row) = (place_of(&mut shell, 5..6), place_of(&mut shell, 14..15));
        let area = bounds(&mut shell, "editor-text-area").expect("the text is drawn");
        let to = if case == "the margin" { point(area.left() + px(3.0), row.y) } else { point(row.x, area.center().y) };

        // Act
        drag(&mut shell, from, to, Modifiers::none());

        // Assert
        assert_eq!(shell.fixture.text(), expected, "case: {case}");
    }
}

/// Covers TEXTDRAG-016: over a sticky line the text goes into that line, as a click there goes to it, and not into the row beneath; the drop caret is in it.
#[test]
fn drag_when_the_pointer_is_over_a_sticky_line_should_drop_into_that_line() {
    for (case, is_in_margin, character) in [("the text", false, 10), ("the margin", true, 0)] {
        // Arrange
        let mut shell = shell_with_code(true).expect("the window can be set up");
        scroll_down(&shell.fixture, 60);
        let (class, step) = (line_range(&code(), 3), line_range(&code(), 80));
        let name = step.start + 12..step.start + 16;
        select(&mut shell, name.clone());
        let from = place_of(&mut shell, name.start + 1..name.start + 2);
        let lines = bounds(&mut shell, "editor-sticky-lines").expect("there are sticky lines");
        // The sticky line of the class is the second of three.
        let at_character = beginning_of(&mut shell, step.start + 10).x;
        let to = point(if is_in_margin { lines.left() + px(3.0) } else { at_character }, lines.center().y);

        // Act
        press(&mut shell, from, Modifiers::none());
        move_to(&mut shell, to, Modifiers::none());
        let place = dragged(&shell)["place"].clone();
        let caret = bounds(&mut shell, DROP_CARET);
        release(&mut shell, to, Modifiers::none());

        // Assert
        let target = class.start + character;
        assert_eq!(place, json!({ "pane": null, "offset": target }), "case: {case}");
        let caret = caret.expect("the drop caret is drawn");
        assert!(caret.top() < to.y && caret.bottom() > to.y, "case: {case}, {caret:?} is at {to:?}");
        let mut expected = code();
        expected.replace_range(name, "");
        expected.insert_str(target, "Step");
        assert_eq!(shell.fixture.text(), expected, "case: {case}");
        assert_eq!(number_at(&shell.fixture, "/caret/line"), 3, "case: {case}");
    }
}

/// Covers TEXTDRAG-010, TEXTDRAG-012, TEXTDRAG-016 and INVISCHAR-031: behind a placeholder the text goes where the pointer is, and the drop caret is there, in
/// a sticky line and in a row of the text.
#[test]
fn drag_when_the_place_is_behind_a_placeholder_should_drop_where_the_pointer_is() {
    for (case, line, row_of_lines, characters) in [("a sticky line", 3, Some(1.5), 4), ("a row of the text", 70, None, 12)] {
        // Arrange
        let mut shell = shell_with_placeholders(&[line]).expect("the window can be set up");
        let text = shell.fixture.text();
        let step = line_range(&text, 80);
        select(&mut shell, step.start + 12..step.start + 16);
        let from = place_of(&mut shell, step.start + 13..step.start + 14);
        // The place is two characters behind the placeholder, which has three bytes and six letters.
        let target = line_range(&text, line).start + characters + 3 + 2;
        let column = beginning_of(&mut shell, step.start + 1).x - beginning_of(&mut shell, step.start).x;
        let to = match row_of_lines {
            Some(rows) => {
                let lines = bounds(&mut shell, "editor-sticky-lines").expect("there are sticky lines");
                let left = beginning_of(&mut shell, step.start).x;
                point(left + column * 12.0, lines.top() + px(rows * rustide_theme::Theme::dark().metrics.editor_line_height.get()))
            }
            None => beginning_of(&mut shell, target),
        };

        // Act
        press(&mut shell, from, Modifiers::none());
        move_to(&mut shell, to, Modifiers::none());
        let place = dragged(&shell)["place"].clone();
        let caret = bounds(&mut shell, DROP_CARET);
        shell.window.simulate_keystrokes("escape");

        // Assert
        assert_eq!(place, json!({ "pane": null, "offset": target }), "case: {case}");
        let caret = caret.expect("the drop caret is drawn");
        assert!((caret.left() - to.x).abs() < column * 0.6, "case: {case}, {caret:?} is at {to:?}");
    }
}

/// Covers TEXTDRAG-016: in a row that sticky lines cover in part, the drop caret is drawn in the part that can be seen.
#[test]
fn drag_when_the_row_is_covered_in_part_should_draw_the_caret_below_the_sticky_lines() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();
    let line_height = rustide_theme::Theme::dark().metrics.editor_line_height.get();
    let center = bounds(&mut shell, "editor-text-area").expect("the text is drawn").center();
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-line_height / 2.0)));
    shell.window.simulate_event(ScrollEvent { position: center, delta, ..ScrollEvent::default() });
    shell.draw();
    let step = line_range(&code(), 80);
    select(&mut shell, step.start + 12..step.start + 16);
    let from = place_of(&mut shell, step.start + 13..step.start + 14);
    let lines = bounds(&mut shell, "editor-sticky-lines").expect("there are sticky lines");

    // Act
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, point(from.x, lines.bottom() + px(2.0)), Modifiers::none());

    // Assert
    let caret = bounds(&mut shell, DROP_CARET).expect("the drop caret is drawn");
    assert!((caret.top() - lines.bottom()).abs() < px(0.1), "{caret:?} begins below {lines:?}");
    assert!(caret.size.height > px(0.0) && caret.size.height < px(line_height), "a part of the row: {caret:?}");
}

/// Covers TEXTDRAG-013: near the lower and the upper edge each move scrolls the text by a row, and the release does not scroll.
#[test]
fn drag_when_the_pointer_is_near_an_edge_should_scroll_a_row_with_each_move() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("Lines.txt", &text).expect("the window can be set up");
    let line = line_range(&text, 3);
    select(&mut shell, line.clone());
    let from = place_of(&mut shell, line.start + 1..line.start + 2);
    let area = bounds(&mut shell, "editor-text-area").expect("the text is drawn");
    let near_bottom = |nudge: f32| point(from.x + px(nudge), area.bottom() - px(3.0));

    // Act
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, near_bottom(0.0), Modifiers::none());
    let after_one = shell.lines_in_view().0;
    move_to(&mut shell, near_bottom(1.0), Modifiers::none());
    let after_two = shell.lines_in_view().0;
    move_to(&mut shell, point(from.x, area.top() + px(3.0)), Modifiers::none());
    let after_top = shell.lines_in_view().0;
    release(&mut shell, area.center(), Modifiers::none());

    // Assert
    assert_eq!((after_one, after_two, after_top), (2, 3, 2));
    assert_ne!(shell.fixture.text(), text, "the text was dropped");
}

/// Covers TEXTDRAG-013: near the right edge the text scrolls sideways, but only as far as the widest line reaches.
#[test]
fn drag_when_the_pointer_is_near_the_right_edge_should_scroll_sideways_only_over_text() {
    for (case, tail, scrolls) in [("a line wider than the view", 1_000, true), ("only short lines", 1, false)] {
        // Arrange
        let text = format!("one two\n{}\n", "x".repeat(tail));
        let mut shell = SurfaceShell::new("Wide.txt", &text).expect("the window can be set up");
        select(&mut shell, 0..4);
        let from = place_of(&mut shell, 1..2);
        let area = bounds(&mut shell, "editor-text-area").expect("the text is drawn");
        let scroll_bar = rustide_theme::Theme::dark().metrics.editor_scroll_bar_width.get();
        let before = beginning_of(&mut shell, 6).x;

        // Act
        press(&mut shell, from, Modifiers::none());
        move_to(&mut shell, point(area.right() - px(scroll_bar + 2.0), from.y), Modifiers::none());
        shell.window.simulate_keystrokes("escape");
        shell.draw();

        // Assert
        assert_eq!(beginning_of(&mut shell, 6).x < before, scrolls, "case: {case}");
    }
}

/// Covers TEXTDRAG-030: text goes from one pane of a split editor to the other, which has the focus then.
#[test]
fn drag_when_the_other_pane_gets_the_text_should_give_that_pane_the_focus() {
    // Arrange
    let mut shell = shell_with_selection().expect("the window can be set up");
    shell.run("window.split-editor", &[]);
    shell.mark(&LOWER, &[5..6, 19..20]);
    let scale = shell.window.update(|window, _| window.scale_factor());
    let places: Vec<Point<Pixels>> = shell
        .painted(lower_fill)
        .iter()
        .map(|quad| quad.bounds.center())
        .map(|center| point(px(center.x.as_f32() / scale - 2.5), px(center.y.as_f32() / scale)))
        .collect();
    let (upper_target, lower_source) = (places[1], places[2]);

    // Act
    press(&mut shell, lower_source, Modifiers::none());
    move_to(&mut shell, upper_target, Modifiers::none());
    let place = dragged(&shell)["place"].clone();
    let caret = bounds(&mut shell, DROP_CARET).expect("the drop caret is drawn");
    release(&mut shell, upper_target, Modifiers::none());

    // Assert
    assert_eq!(place, json!({ "pane": "upper", "offset": 19 }));
    assert!(caret.top() <= upper_target.y && caret.bottom() >= upper_target.y, "in the upper pane");
    let state = shell.fixture.state();
    assert_eq!((&state["text"], &state["split"]["focusedPane"]), (&json!("one three\nfour two five\n"), &json!("upper")));
    assert_eq!(state["selection"], json!({ "anchor": 15, "head": 19 }));
}

/// Covers TEXTDRAG-031 and TEXTDRAG-044: text dragged out of the peek view is copied, also without Ctrl, and the document has the keyboard then.
#[test]
fn drag_when_the_text_is_from_the_peek_view_should_copy_it_into_the_document() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    let to = beginning_of(&mut shell, 0);
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.fixture.settle();
    shell.draw();
    select(&mut shell, 19..24);
    let scale = shell.window.update(|window, _| window.scale_factor());
    let selected = shell.painted(selection_fill).first().map(|quad| quad.bounds.center()).expect("the selection in the peek view is drawn");
    let from = point(px(selected.x.as_f32() / scale), px(selected.y.as_f32() / scale));

    // Act
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, to, Modifiers::none());
    let during = dragged(&shell);
    release(&mut shell, to, Modifiers::none());

    // Assert
    assert_eq!(during, json!({ "source": "peekView", "isCopy": true, "place": { "pane": null, "offset": 0 } }));
    assert_eq!((shell.fixture.text(), shell.fixture.selection()), (format!("class{USE}"), (0, 5)));
    assert_eq!(peek(&shell.fixture)["hasKeyboard"], json!(false));
}

/// Covers TEXTDRAG-031: nothing can be dropped into the peek view, and a press there on a selection that does not move puts the caret there.
#[test]
fn drag_when_the_pointer_is_over_the_peek_view_should_drop_nothing() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.fixture.settle();
    shell.draw();
    let name = beginning_of(&mut shell, 7);
    drag(&mut shell, name, name, Modifiers::none());
    select(&mut shell, 6..9);
    let view = bounds(&mut shell, "editor-embedded").expect("the peek view is drawn").center();

    // Act
    press(&mut shell, name, Modifiers::none());
    move_to(&mut shell, view, Modifiers::none());
    let place = dragged(&shell)["place"].clone();
    release(&mut shell, view, Modifiers::none());

    // Assert
    assert_eq!(place, Value::Null);
    assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), (USE, (6, 9)));
    assert_eq!(dragged(&shell), Value::Null);
}

/// Covers TEXTDRAG-002 and TEXTDRAG-031: in the peek view too, a press on a selection without a move puts the caret there on the release.
#[test]
fn press_when_it_is_in_the_peek_view_should_put_the_caret_there_on_release() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.fixture.settle();
    shell.draw();
    select(&mut shell, 19..24);
    let scale = shell.window.update(|window, _| window.scale_factor());
    let selected = shell.painted(selection_fill).first().map(|quad| quad.bounds.center()).expect("the selection in the peek view is drawn");
    let at = point(px(selected.x.as_f32() / scale), px(selected.y.as_f32() / scale));

    // Act
    press(&mut shell, at, Modifiers::none());
    let pressed = peek(&shell.fixture)["editor"]["selection"].clone();
    release(&mut shell, at, Modifiers::none());

    // Assert
    let released = peek(&shell.fixture)["editor"]["selection"].clone();
    assert_eq!(pressed, json!({ "anchor": 19, "head": 24 }));
    assert_eq!(released["anchor"], released["head"], "nothing is selected any more: {released}");
    assert!(released["head"].as_u64().is_some_and(|head| (20..24).contains(&head)), "{released}");
}

/// Covers TEXTDRAG-043: the setting is registered, so that it is kept, with a description.
#[test]
fn setting_when_the_editor_is_registered_should_be_there() {
    // Arrange
    let shell = SurfaceShell::new("Text.txt", TEXT).expect("the window can be set up");

    // Act
    let names = shell.fixture.setting_names();

    // Assert
    assert!(names.contains(&SETTING), "{names:?}");
}

/// A window whose whole room takes text.
struct TakingWindow(Rc<RefCell<Vec<String>>>);

impl Render for TakingWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let taken = Rc::clone(&self.0);
        div().relative().size_full().child(text_drop_area("taker", |_| true, move |text, _| taken.borrow_mut().push(text.to_owned())))
    }
}

/// Opens a [`TakingWindow`] beside the window of `shell`, and returns what it takes and a place in it as the window of `shell` sees that.
fn open_taker(shell: &mut SurfaceShell) -> (Rc<RefCell<Vec<String>>>, Point<Pixels>) {
    let taken = Rc::<RefCell<Vec<String>>>::default();
    let shown = Rc::clone(&taken);
    let place = shell.window.update(|drawn, app| {
        let own = drawn.bounds();
        let beside = Bounds::new(point(own.right() + px(20.0), own.top()), size(px(300.0), px(200.0)));
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(beside)), ..WindowOptions::default() };
        app.open_window(options, |_, opened_app| opened_app.new(|_| TakingWindow(shown))).detach();
        beside.center() - own.origin
    });
    shell.window.run_until_parked();
    shell.draw();
    (taken, place)
}

/// Covers TEXTDRAG-033: what takes text gets a copy with or without Ctrl, the state says where the pointer is, and the document stays as it is, also without
/// scrolling.
#[test]
fn drag_when_something_else_takes_the_text_should_leave_the_document_alone() {
    for is_control_held in [false, true] {
        // Arrange
        let mut shell = shell_with_selection().expect("the window can be set up");
        let (taken, target) = open_taker(&mut shell);
        let from = place_of(&mut shell, 5..6);
        let modifiers = Modifiers { control: is_control_held, ..Modifiers::default() };

        // Act
        press(&mut shell, from, Modifiers::none());
        move_to(&mut shell, target, modifiers);
        shell.window.simulate_modifiers_change(modifiers);
        shell.draw();
        let (during, has_badge, caret) = (dragged(&shell), bounds(&mut shell, COPY_BADGE).is_some(), bounds(&mut shell, DROP_CARET));
        release(&mut shell, target, modifiers);

        // Assert
        assert_eq!(during, json!({ "source": "document", "isCopy": true, "place": null, "dropArea": "taker" }));
        assert_eq!((has_badge, caret), (true, None));
        assert_eq!(taken.take(), ["two "]);
        assert_eq!((shell.fixture.text(), shell.fixture.selection(), dragged(&shell)), (TEXT.to_owned(), (4, 8), Value::Null));
    }
}

/// Covers TEXTDRAG-031 and TEXTDRAG-033: text of the peek view can be dropped on what takes text too.
#[test]
fn drag_when_text_of_the_peek_view_is_dropped_on_something_else_should_give_that_text() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.fixture.settle();
    shell.draw();
    let (taken, target) = open_taker(&mut shell);
    select(&mut shell, 0..5);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let marked = shell.painted(selection_fill).first().map(|quad| quad.bounds.center()).expect("the selection is in view");
    let from = point(px(marked.x.as_f32() / scale), px(marked.y.as_f32() / scale));

    // Act
    press(&mut shell, from, Modifiers::none());
    move_to(&mut shell, target, Modifiers::none());
    let during = dragged(&shell);
    release(&mut shell, target, Modifiers::none());

    // Assert
    assert_eq!(during, json!({ "source": "peekView", "isCopy": true, "place": null, "dropArea": "taker" }));
    assert_eq!(taken.take().iter().map(String::len).collect::<Vec<_>>(), [5]);
    assert_eq!(shell.fixture.text(), USE);
}
