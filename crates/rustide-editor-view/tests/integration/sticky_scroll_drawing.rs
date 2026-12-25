//! Integration tests for the sticky lines as they are drawn and pointed at (specs/editor/sticky-scroll.md): in one pane, in two and in the peek view.

use std::slice;

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use rustide_language::SymbolRelation;
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    embedded_box::{EMBEDDED_BOX, embed},
    peek_definition::{location, peek, peeking_shell_on},
    sticky_scroll::{MAXIMUM, STICKY_SCROLL, code, number_at, put_caret_on, scroll_down, shell_with_code, shell_with_placeholders, sticky_numbers},
    text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill},
};

/// The debug selector of the sticky lines.
const STICKY_LINES: &str = "editor-sticky-lines";

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// Returns where the element `selector` is, or an empty place when it is not drawn, which fails the test that needs it.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Presses `button` at `position` with `modifiers` for the `click_count`th time and releases it, and draws what came of it.
fn press(shell: &mut SurfaceShell, (button, modifiers, click_count): (MouseButton, Modifiers, usize), position: Point<Pixels>) {
    shell.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    shell.draw();
    shell.draw();
}

/// Clicks with the left button at `position`.
fn click(shell: &mut SurfaceShell, position: Point<Pixels>) {
    press(shell, (MouseButton::Left, Modifiers::none(), 1), position);
}

/// Returns a window with the code scrolled by `rows` rows, with the caret on line 80 and three sticky lines.
///
/// # Errors
///
/// Returns why the window could not be set up.
fn scrolled_shell(rows: usize) -> Result<SurfaceShell, String> {
    let mut shell = shell_with_code(true)?;
    scroll_down(&shell.fixture, rows);
    put_caret_on(&shell.fixture, 80);
    shell.draw();
    Ok(shell)
}

/// Returns the middle of the row `row`, counted from 0, of the sticky lines, `across` pixels from their left edge.
fn in_sticky_line(shell: &mut SurfaceShell, row: f32, across: f32) -> Point<Pixels> {
    let lines = bounds(shell, STICKY_LINES);
    point(lines.left() + px(across), lines.top() + px((row + 0.5) * Theme::dark().metrics.editor_line_height.get()))
}

/// Returns the sticky lines of the pane at `index` of the split, counted from the top.
fn pane_numbers(fixture: &EditorFixture, index: usize) -> Option<Vec<u64>> {
    fixture.state().pointer(&format!("/split/panes/{index}")).and_then(sticky_numbers)
}

/// Turns the wheel by `rows` rows down with `modifiers` over `position`, and draws what came of it.
fn turn_wheel(shell: &mut SurfaceShell, position: Point<Pixels>, rows: f32, modifiers: Modifiers) {
    shell.window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(point(0.0, -rows)), modifiers, ..ScrollEvent::default() });
    shell.draw();
}

/// Covers STICKY-010: the lines are drawn from the top of the text over its whole width, as high as they are many, with the line below them at their end,
/// over what is selected beneath.
#[test]
fn sticky_lines_when_drawn_should_lie_over_the_text_with_a_line_below_them() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");

    // Act
    let head = line_range(&code(), 80).start.to_string();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", &head)]);

    // Assert
    let (lines, area) = (bounds(&mut shell, STICKY_LINES), bounds(&mut shell, "editor-text-area"));
    let line_height = Theme::dark().metrics.editor_line_height.get();
    let count = shell.fixture.state().get("stickyLines").and_then(Value::as_array).map_or(0, Vec::len);
    assert!(count > 0, "there are sticky lines");
    let rows = f32::from(lines.size.height) / line_height;
    assert!((rows - f32::from(u8::try_from(count).unwrap_or(u8::MAX))).abs() < 0.01, "{count} lines are {rows} rows high");
    assert_eq!((lines.origin, lines.right() < area.right()), (area.origin, true), "they begin at the top left and leave the scroll bar free");
    let scale = shell.window.update(|window, _| window.scale_factor());
    let border = shell.painted(|colors| colors.sticky_lines_border).last().map(|quad| quad.bounds).expect("STICKY-010: a line is below them");
    assert!((border.bottom().as_f32() / scale - f32::from(lines.bottom())).abs() < 0.01, "it is at their lower edge");
    let quads = shell.window.update(|window, _| window.painted_quads());
    let colors = Theme::dark().colors;
    let last_place = |color| quads.iter().rposition(|quad| quad.background.as_solid() == Some(to_color(color)));
    let (selection, line) = (last_place(colors.selection_fill), last_place(colors.sticky_lines_border));
    assert!(selection.is_some() && selection < line, "STICKY-011: what is selected is beneath: {selection:?}, {line:?}");
}

/// Covers STICKY-010: without sticky lines nothing is drawn of them.
#[test]
fn sticky_lines_when_there_are_none_should_not_be_drawn() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");

    // Act
    let at_the_top = shell.window.debug_bounds(STICKY_LINES);
    scroll_down(&shell.fixture, 60);
    shell.draw();
    let scrolled = shell.window.debug_bounds(STICKY_LINES);
    shell.fixture.choose_setting(STICKY_SCROLL, json!(false));
    shell.draw();
    let off = shell.window.debug_bounds(STICKY_LINES);

    // Assert
    assert_eq!((at_the_top.is_some(), scrolled.is_some(), off.is_some()), (false, true, false));
}

/// Covers STICKY-003: the last line is pushed out by as much as its block has left, so what is drawn gets lower with it.
#[test]
fn sticky_lines_when_a_block_ends_should_get_lower_by_parts_of_a_row() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 104);
    shell.draw();
    let whole = bounds(&mut shell, STICKY_LINES);
    let half_a_row = Theme::dark().metrics.editor_line_height.get() / 2.0;

    // Act
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-half_a_row)));
    shell.window.simulate_event(ScrollEvent { position: whole.center(), delta, ..ScrollEvent::default() });
    shell.draw();

    // Assert
    let pushed = bounds(&mut shell, STICKY_LINES);
    assert_eq!(sticky_numbers(&shell.fixture.state()), Some(vec![1, 3, 5]));
    assert!((f32::from(whole.size.height - pushed.size.height) - half_a_row).abs() < 0.01, "{whole:?} became {pushed:?}");
}

/// Covers STICKY-004: in a low window they take no more than half of the rows.
#[test]
fn sticky_lines_when_the_window_is_low_should_leave_half_of_the_text_free() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    let line_height = Theme::dark().metrics.editor_line_height.get();
    let around = 1_000.0 - f32::from(bounds(&mut shell, "editor-text-area").size.height);

    for (rows, expected) in [(5.0, vec![3, 5]), (3.0, vec![5]), (1.0, Vec::new())] {
        // Act
        shell.window.simulate_resize(gpui::size(px(1_600.0), px(around + (rows + 0.5) * line_height)));
        shell.draw();
        shell.draw();

        // Assert
        assert_eq!(sticky_numbers(&shell.fixture.state()), Some(expected), "{rows} rows");
    }
}

/// Covers STICKY-015: a click goes to the line, with the caret at the character under the pointer, and Navigate Backward goes back.
#[test]
fn sticky_line_when_clicked_should_take_the_caret_there() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    let text = in_sticky_line(&mut shell, 1.0, 0.0);
    shell.mark(&LOWER, slice::from_ref(&line_range(&code(), 80)));
    let scale = shell.window.update(|window, _| window.scale_factor());
    let step = shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("line 80 is in view");
    // The marked line has 12 spaces and 7 characters.
    let character = step.size.width.as_f32() / scale / 19.0;
    let text_left = step.left().as_f32() / scale;

    // Act
    click(&mut shell, point(px(text_left + 10.0 * character), text.y));
    let state = shell.fixture.state();
    shell.run("view.navigate-backward", &[]);

    // Assert
    assert_eq!(state.get("caret"), Some(&json!({ "line": 3, "character": 11 })));
    assert_eq!(state.get("firstVisibleLine"), Some(&json!(3)), "the line itself is shown");
    assert_eq!(sticky_numbers(&state), Some(vec![1]));
    assert_eq!(number_at(&shell.fixture, "/caret/line"), 80);
}

/// Covers STICKY-015 and INVISCHAR-031: behind a placeholder in a sticky line a click takes the caret to the character that is drawn there.
#[test]
fn sticky_line_when_clicked_behind_a_placeholder_should_take_the_caret_to_the_character_there() {
    // Arrange: `class Basket` is drawn from column 10 on, behind 4 spaces and the 6 letters of the placeholder.
    let mut shell = shell_with_placeholders(&[3]).expect("the window can be set up");
    let line = in_sticky_line(&mut shell, 1.0, 0.0);
    let text = shell.fixture.text();
    shell.mark(&LOWER, slice::from_ref(&line_range(&text, 80)));
    let scale = shell.window.update(|window, _| window.scale_factor());
    let step = shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("line 80 is in view");
    // The marked line has 12 spaces and 7 characters.
    let character = step.size.width.as_f32() / scale / 19.0;
    let text_left = step.left().as_f32() / scale;

    // Act
    click(&mut shell, point(px(text_left + 14.0 * character), line.y));

    // Assert
    assert_eq!(shell.fixture.state().get("caret"), Some(&json!({ "line": 3, "character": 10 })), "before the last letter of `class`");
}

/// Covers STICKY-015: a click left of the text goes to the start of the line, and neither a key held nor a further click selects anything.
#[test]
fn sticky_line_when_clicked_in_the_margin_or_with_keys_should_select_nothing() {
    let cases = [
        (Modifiers::none(), 1),
        (Modifiers::shift(), 1),
        (Modifiers { control: true, ..Modifiers::none() }, 1),
        (Modifiers { alt: true, ..Modifiers::none() }, 1),
        (Modifiers::none(), 2),
        (Modifiers::none(), 3),
    ];
    for (modifiers, click_count) in cases {
        // Arrange
        let mut shell = scrolled_shell(60).expect("the window can be set up");
        let position = in_sticky_line(&mut shell, 2.0, 3.0);

        // Act
        press(&mut shell, (MouseButton::Left, modifiers, click_count), position);
        shell.window.simulate_mouse_move(position + point(px(300.0), px(200.0)), Some(MouseButton::Left), modifiers);
        shell.draw();

        // Assert
        let start = u64::try_from(line_range(&code(), 5).start).unwrap_or_default();
        assert_eq!(shell.fixture.selection(), (start, start), "{modifiers:?}, click {click_count}");
        assert_eq!(shell.fixture.state().get("selections").and_then(Value::as_array).map(Vec::len), Some(1));
    }
}

/// Covers STICKY-016: a click with the right button opens a menu of one row, which turns the lines off, and leaves the caret.
#[test]
fn sticky_line_when_clicked_with_the_right_button_should_open_a_menu_that_turns_them_off() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    let position = in_sticky_line(&mut shell, 1.0, 400.0);

    // Act
    press(&mut shell, (MouseButton::Right, Modifiers::none(), 1), position);
    let (first, second) = (shell.window.debug_bounds("menu-0-row-0"), shell.window.debug_bounds("menu-0-row-1"));
    let caret = number_at(&shell.fixture, "/caret/line");
    click(&mut shell, first.unwrap_or_default().center());

    // Assert
    assert!(first.is_some() && second.is_none(), "the menu has one row");
    assert_eq!(caret, 80);
    assert_eq!(sticky_numbers(&shell.fixture.state()), Some(Vec::new()));
}

/// Covers STICKY-017: the wheel over the lines scrolls the text, and with Ctrl it zooms.
#[test]
fn wheel_when_turned_over_sticky_lines_should_scroll_and_with_ctrl_zoom() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    let position = in_sticky_line(&mut shell, 1.0, 400.0);
    let first = number_at(&shell.fixture, "/firstVisibleLine");

    // Act
    turn_wheel(&mut shell, position, 4.0, Modifiers::none());
    let scrolled = number_at(&shell.fixture, "/firstVisibleLine");
    turn_wheel(&mut shell, position, -1.0, Modifiers { control: true, ..Modifiers::none() });

    // Assert
    assert_eq!(scrolled, first + 4);
    assert!(number_at(&shell.fixture, "/zoomPercent") > 100);
}

/// Covers STICKY-023: a selection that is dragged onto the sticky lines goes on to the text beneath them, which comes into view.
#[test]
fn drag_when_it_goes_onto_the_sticky_lines_should_select_the_text_beneath() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    let covered = in_sticky_line(&mut shell, 1.0, 400.0);
    let start = covered + point(px(0.0), px(200.0));

    // Act
    shell.window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_move(covered, Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_up(covered, MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    let (anchor, head) = shell.fixture.selection();
    assert!(head < anchor, "the selection goes up");
    assert_eq!(number_at(&shell.fixture, "/caret/line"), 62, "the line beneath the pointer, not the sticky one");
    assert_eq!(number_at(&shell.fixture, "/firstVisibleLine"), 62);
}

/// Covers STICKY-012, STICKY-015 and STICKY-033: each pane has lines of its own, follows the settings, and gets the focus when one of its lines is clicked.
#[test]
fn split_editor_when_its_panes_are_scrolled_should_have_sticky_lines_in_each() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    shell.run(SPLIT, &[]);
    scroll_down(&shell.fixture, 60);
    shell.draw();
    let lower_only = (pane_numbers(&shell.fixture, 0), pane_numbers(&shell.fixture, 1));

    // Act
    shell.run("window.next-split-pane", &[]);
    scroll_down(&shell.fixture, 130);
    shell.draw();
    let both = (pane_numbers(&shell.fixture, 0), pane_numbers(&shell.fixture, 1));
    shell.fixture.choose_setting(MAXIMUM, json!(1));
    shell.draw();
    let one_each = (pane_numbers(&shell.fixture, 0), pane_numbers(&shell.fixture, 1));
    let lower = bounds(&mut shell, "editor-pane-lower");
    click(&mut shell, lower.origin + point(px(3.0), px(5.0)));

    // Assert
    assert_eq!(lower_only, (Some(Vec::new()), Some(vec![1, 3, 5])));
    assert_eq!(both, (Some(vec![1, 3, 108]), Some(vec![1, 3, 5])));
    assert_eq!(one_each, (Some(vec![108]), Some(vec![5])));
    let state = shell.fixture.state();
    assert_eq!(state.pointer("/split/focusedPane"), Some(&json!("lower")));
    assert_eq!(state.pointer("/split/panes/1/caret"), Some(&json!({ "line": 5, "character": 1 })));
    assert_eq!(state.pointer("/split/panes/1/firstVisibleLine"), Some(&json!(5)));
}

/// Covers STICKY-012 and STICKY-040: the peek view has sticky lines for what is at its top, and its text in view begins with them.
#[test]
fn peek_view_when_its_text_is_scrolled_should_have_sticky_lines_of_its_own() {
    // Arrange
    let (mut shell, service, _target) = peeking_shell_on("class Use { Target target; }\nclass Other;\n").expect("the window can be set up");
    shell.fixture.choose_setting(STICKY_SCROLL, json!(true));
    let basket = shell.fixture.file("Basket.cs", code()).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&basket, 60, 13, 17)]);
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);

    // Act
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    shell.fixture.wait_for_structure();
    shell.draw();

    // Assert
    let inside = peek(&shell.fixture).get("editor").cloned().unwrap_or_default();
    assert_eq!(sticky_numbers(&inside), Some(vec![1, 3, 5]), "{inside}");
    let first = inside.get("firstVisibleLine").and_then(Value::as_u64).unwrap_or_default();
    assert!(first > 5 && first <= 60, "the definition is not covered: {first}");
    let text = inside.get("visibleText").and_then(Value::as_str).unwrap_or_default();
    assert!(text.starts_with("namespace Shop\n    class Basket\n        void Fill()\n            Step();\n"), "{text}");
    let (lines, view) = (bounds(&mut shell, STICKY_LINES), bounds(&mut shell, "editor-embedded"));
    assert!(lines.top() > view.top() && lines.bottom() < view.bottom(), "they are inside the view: {lines:?} in {view:?}");
    assert_eq!(sticky_numbers(&shell.fixture.state()), Some(Vec::new()), "the document around it is not scrolled");
}

/// Covers STICKY-010 and PEEK-018: a box that is scrolled under the sticky lines leaves them free, so that a click there goes to the line.
#[test]
fn sticky_line_when_an_embedded_box_is_scrolled_under_it_should_take_the_click() {
    // Arrange
    let mut shell = scrolled_shell(60).expect("the window can be set up");
    embed(&mut shell, 70);
    let mut rows = 0;
    while bounds(&mut shell, EMBEDDED_BOX).top() >= bounds(&mut shell, STICKY_LINES).top() && rows < 100 {
        let position = bounds(&mut shell, "editor-text-area").center();
        turn_wheel(&mut shell, position, 1.0, Modifiers::none());
        rows += 1;
    }
    let (covered, lines) = (bounds(&mut shell, EMBEDDED_BOX), bounds(&mut shell, STICKY_LINES));
    let sticky = sticky_numbers(&shell.fixture.state()).expect("there are sticky lines");
    let position = in_sticky_line(&mut shell, 1.0, 300.0);

    // Act
    click(&mut shell, position);

    // Assert
    assert!(covered.contains(&position) && lines.contains(&position), "the box reaches under the lines: {covered:?}, {lines:?}");
    assert_eq!(Some(number_at(&shell.fixture, "/caret/line")), sticky.get(1).copied());
}
