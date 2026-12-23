//! Integration tests for what the panes of a split editor show when they are made, squeezed and removed (specs/editor/split-editor.md, SPLIT-004, SPLIT-005,
//! SPLIT-016, SPLIT-017), and for what is open in a pane or worked out for it when the focus is in the other one (SPLIT-015).

use std::{ops::Range, path::Path, sync::Arc};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_editor::{NavigationOutline, fixtures::FakeNavigationProvider};
use rustide_language::{CompletionItemKind, InheritanceMarginItem, InheritanceRelationship, InheritanceTarget, fixtures::FakeLanguageService};
use rustide_text::LineIndex;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, line_range, numbered_lines},
};

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// The command that goes to the next pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// The upper pane in the state.
const UPPER: &str = "/panes/0";

/// The lower pane in the state.
const LOWER: &str = "/panes/1";

/// Returns what the state of the active document in `fixture` says at `pointer` of its split, or `null`. An empty pointer is the whole split.
fn split_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().get("split").and_then(|split| split.pointer(pointer)).cloned().unwrap_or(Value::Null)
}

/// Returns the line of the caret and the first line in view of the pane at `pane`, counted from 1.
fn caret_and_top(fixture: &EditorFixture, pane: &str) -> (Option<u64>, Option<u64>) {
    let number = |name: &str| split_at(fixture, &format!("{pane}/{name}")).as_u64();
    (number("caret/line"), number("firstVisibleLine"))
}

/// Returns the line of the caret and the first line in view of the document, counted from 1.
fn document_caret_and_top(fixture: &EditorFixture) -> (Option<u64>, Option<u64>) {
    let state = fixture.state();
    (state.pointer("/caret/line").and_then(Value::as_u64), state.get("firstVisibleLine").and_then(Value::as_u64))
}

/// Returns how many rows the pane with the focus shows, the one cut off at the end included.
fn rows_in_view(fixture: &EditorFixture) -> u64 {
    fixture.state().get("visibleRowCount").and_then(Value::as_u64).unwrap_or_default()
}

/// Puts the caret of the pane with the focus at the beginning of the line `line` of `text`, counted from 1.
fn put_caret_on_line(shell: &mut SurfaceShell, text: &str, line: usize) {
    let offset = line_range(text, line).start.to_string();
    shell.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
}

/// Returns where the element `selector` of the window of `shell` is, or an empty place at the origin when it is not drawn, which fails the test that needs it.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Returns a place in the text of the pane `selector`, a quarter of its width and height from its top left corner.
fn in_text_of(shell: &mut SurfaceShell, selector: &'static str) -> Point<Pixels> {
    let pane = bounds(shell, selector);
    point(pane.left() + pane.size.width / 4.0, pane.top() + pane.size.height / 4.0)
}

/// Turns the wheel by `rows` rows down, with the pointer in the middle of the element `selector`, and draws what came of it.
fn scroll_down_over(shell: &mut SurfaceShell, selector: &'static str, rows: f32) {
    let position = bounds(shell, selector).center();
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-rows * Theme::dark().metrics.editor_line_height.get())));
    shell.window.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    shell.draw();
}

/// Presses `button` at `position` and releases it, and draws what came of it.
fn click(shell: &mut SurfaceShell, button: MouseButton, position: Point<Pixels>) {
    let modifiers = Modifiers::none();
    shell.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count: 1 });
    shell.draw();
    shell.draw();
}

/// Drags the divider until the pointer is `distance` below the top of the panes, or to their bottom without one, and releases it there when `releases` says so.
fn drag_divider(shell: &mut SurfaceShell, distance: Option<f32>, releases: bool) {
    let divider = bounds(shell, "editor-split-divider").center();
    let (top, bottom) = (bounds(shell, "editor-pane-upper").top(), bounds(shell, "editor-pane-lower").bottom());
    let end = point(divider.x, distance.map_or(bottom, |below| top + px(below)));
    shell.window.simulate_mouse_down(divider, MouseButton::Left, Modifiers::none());
    shell.draw();
    for place in [point(divider.x, (divider.y + end.y) / 2.0), end] {
        shell.window.simulate_mouse_move(place, Some(MouseButton::Left), Modifiers::none());
        shell.draw();
    }
    if releases {
        shell.window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        shell.draw();
    }
}

/// Opens a split editor with a text of 200 lines, the caret of the upper pane on line 7 and that of the lower one on line 9, and both panes at the first line.
/// The focus is in the upper pane when `is_upper_focused` says so, otherwise in the lower one.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn split_with_two_carets(is_upper_focused: bool) -> Result<SurfaceShell, String> {
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text)?;
    shell.run(SPLIT, &[]);
    put_caret_on_line(&mut shell, &text, 9);
    shell.run(NEXT_PANE, &[]);
    put_caret_on_line(&mut shell, &text, 7);
    if !is_upper_focused {
        shell.run(NEXT_PANE, &[]);
    }
    shell.draw();
    Ok(shell)
}

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Opens a split editor on a C# file of 200 lines whose first line has an icon in the inheritance margin.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn split_with_inheritance() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("notes.txt", "notes\n")?;
    let service = Arc::new(FakeLanguageService::default());
    let base =
        InheritanceTarget { relationship: InheritanceRelationship::BaseType, name: "BaseArtist".to_owned(), kind: CompletionItemKind::Class, place: None };
    let artist =
        InheritanceMarginItem { line: LineIndex::new(0), name: "Artist".to_owned(), kind: CompletionItemKind::Class, title: None, targets: vec![base] };
    service.inherit(vec![artist]);
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Lines.cs", &numbered_lines(200))?;
    shell.draw();
    shell.run(SPLIT, &[]);
    shell.draw();
    Ok(shell)
}

/// Returns what the state says of the list that is open from an icon of the inheritance margin, or `null`.
fn inheritance_list(fixture: &EditorFixture) -> Value {
    fixture.state().get("inheritanceMarginMenu").cloned().unwrap_or_default()
}

/// Returns whether the state says that the context menu is open.
fn is_context_menu_open(fixture: &EditorFixture) -> Option<bool> {
    fixture.state().get("isContextMenuOpen").and_then(Value::as_bool)
}

/// Covers SPLIT-005: the new pane starts at the topmost line also when only a part of it is in view, and the lower pane keeps its scroll position while its
/// caret is out of view.
#[test]
fn split_editor_when_the_topmost_line_is_cut_off_should_put_the_caret_of_the_new_pane_at_its_start() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    scroll_down_over(&mut shell, "editor-text-area", 10.75);
    let before = document_caret_and_top(&shell.fixture);

    // Act
    shell.run(SPLIT, &[]);
    shell.draw();

    // Assert
    assert_eq!(before, (Some(1), Some(11)));
    assert_eq!(caret_and_top(&shell.fixture, UPPER), (Some(11), Some(11)));
    assert_eq!(split_at(&shell.fixture, "/panes/0/caret/character"), json!(1));
    assert_eq!(caret_and_top(&shell.fixture, LOWER), before, "the caret of the lower pane was out of view before, so the pane stays where it was");
}

/// Covers SPLIT-005: the lower pane scrolls just far enough for the line of its caret to be its last one, where the split would put that line out of view.
#[test]
fn split_editor_when_the_caret_is_at_the_bottom_should_make_its_line_the_last_one_of_the_lower_pane() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    let rows_before = rows_in_view(&shell.fixture);
    put_caret_on_line(&mut shell, &text, usize::try_from(rows_before).unwrap_or_default());
    let before = document_caret_and_top(&shell.fixture);

    // Act
    shell.run(SPLIT, &[]);
    shell.draw();

    // Assert
    let (caret, top) = caret_and_top(&shell.fixture, LOWER);
    let last = top.unwrap_or_default() + rows_in_view(&shell.fixture);
    assert_eq!((before.1, caret), (Some(1), before.0), "the editor was at its first line and the caret stays");
    assert!(top > before.1, "the lower pane scrolled: {top:?}");
    assert!(caret.is_some_and(|line| line <= last && line + 2 >= last), "line {caret:?} is the last one in view, which begins at {top:?} and ends at {last}");
    assert_eq!(caret_and_top(&shell.fixture, UPPER), (Some(1), Some(1)), "the upper pane has the lines that the editor showed");
}

/// Covers SPLIT-004: in an editor so low that its upper half has no room for a pane, the editor is split all the same, and the divider can be dragged down.
#[test]
fn split_editor_when_nothing_is_left_for_the_upper_pane_should_split_it_and_let_the_divider_be_dragged_down() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "notes\n").expect("the window can be opened");
    let provider = FakeNavigationProvider::new(|snapshot| NavigationOutline::new(Vec::new(), snapshot));
    shell.fixture.register_structure_provider(is_csharp, Arc::new(provider));
    shell.fixture.open("Lines.cs", &numbered_lines(200)).expect("the file can be opened");
    shell.fixture.wait_for_structure();
    shell.draw();
    let (bar, bottom) = (bounds(&mut shell, "navigation-bar"), bounds(&mut shell, "editor-bottom-bar").bottom());
    let window = shell.window.update(|window, _| window.viewport_size());
    // The editor is 22 px of navigation bar and 24 px more, of which the lower half takes 23 and the divider 6.
    shell.window.simulate_resize(size(window.width, window.height - (bottom - bar.bottom()) + px(24.0)));
    shell.draw();
    shell.draw();

    // Act
    shell.run(SPLIT, &[]);
    shell.draw();
    let upper = bounds(&mut shell, "editor-pane-upper");
    let divider = bounds(&mut shell, "editor-split-divider");
    drag_divider(&mut shell, Some(13.0), true);

    // Assert
    assert!(bar.size.height > px(0.0), "the editor has a navigation bar");
    assert!(divider.size.height > px(0.0) && upper.size.height < px(1.0), "the upper pane has no height: {upper:?}, {divider:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the editor is still split");
    let dragged = f32::from(bounds(&mut shell, "editor-pane-upper").size.height);
    assert!((dragged - 10.0).abs() <= 1.0, "the divider followed the pointer: {dragged}");
}

/// Covers SPLIT-016: a pane that is squeezed keeps the line of its caret as its last one, and the other pane keeps its first line.
#[test]
fn divider_when_it_squeezes_a_pane_should_keep_the_line_of_its_caret_in_view() {
    for (case, distance, squeezed, other) in [("the upper pane", 70.0, UPPER, LOWER), ("the lower pane", -70.0, LOWER, UPPER)] {
        // Arrange
        let mut shell = split_with_two_carets(true).expect("the window can be opened");
        let before = (caret_and_top(&shell.fixture, squeezed), caret_and_top(&shell.fixture, other));
        let room = f32::from(bounds(&mut shell, "editor-pane-lower").bottom() - bounds(&mut shell, "editor-pane-upper").top());

        // Act
        drag_divider(&mut shell, Some(if distance > 0.0 { distance } else { room + distance }), true);

        // Assert
        let after = caret_and_top(&shell.fixture, squeezed);
        assert_eq!((before.0.1, after.0), (Some(1), before.0.0), "case: {case}: the caret stays on its line");
        assert!(after.1 > Some(1) && after.1 <= after.0, "case: {case}: the line of the caret is in view: {after:?}");
        assert!(after.0.zip(after.1).is_some_and(|(caret, top)| caret - top <= 4), "case: {case}: and it is the last one: {after:?}");
        assert_eq!(caret_and_top(&shell.fixture, other), before.1, "case: {case}: the other pane keeps its caret and its first line");
    }
}

/// Covers SPLIT-016: a pane whose caret is out of view stays at its lines when it is squeezed.
#[test]
fn divider_when_it_squeezes_a_pane_whose_caret_is_out_of_view_should_leave_the_pane_at_its_lines() {
    // Arrange
    let mut shell = split_with_two_carets(true).expect("the window can be opened");
    scroll_down_over(&mut shell, "editor-pane-upper", 50.0);
    let before = caret_and_top(&shell.fixture, UPPER);

    // Act
    drag_divider(&mut shell, Some(70.0), true);

    // Assert
    assert_eq!(before, (Some(7), Some(51)));
    assert_eq!(caret_and_top(&shell.fixture, UPPER), before);
}

/// Covers SPLIT-017: the pane with the focus stays at either edge. Where it was squeezed away, the line of its caret is the first one then, and where the
/// other pane was, its lines are as they were.
#[test]
fn divider_when_it_is_let_go_at_an_edge_should_keep_the_pane_with_the_focus() {
    let cases = [
        ("the upper pane, to the top", true, Some(0.0), (7, 7)),
        ("the lower pane, to the top", false, Some(0.0), (9, 1)),
        ("the lower pane, to the bottom", false, None, (9, 9)),
        ("the upper pane, to the bottom", true, None, (7, 1)),
    ];

    for (case, is_upper_focused, distance, (caret, top)) in cases {
        // Arrange
        let mut shell = split_with_two_carets(is_upper_focused).expect("the window can be opened");

        // Act
        drag_divider(&mut shell, distance, true);

        // Assert
        assert_eq!(split_at(&shell.fixture, ""), Value::Null, "case: {case}: the editor is one pane");
        assert_eq!(document_caret_and_top(&shell.fixture), (Some(caret), Some(top)), "case: {case}");
    }
}

/// Covers SPLIT-016: with the button still held at an edge the editor stays split, and the divider comes back with the pointer.
#[test]
fn divider_when_it_is_held_at_an_edge_should_leave_the_editor_split() {
    // Arrange
    let mut shell = split_with_two_carets(true).expect("the window can be opened");
    let divider = bounds(&mut shell, "editor-split-divider");

    // Act
    drag_divider(&mut shell, Some(-40.0), false);
    let at_the_edge = (split_at(&shell.fixture, "/focusedPane"), bounds(&mut shell, "editor-pane-upper").size.height);
    shell.window.simulate_mouse_move(divider.center(), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_up(divider.center(), MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(at_the_edge.0, json!("upper"), "the editor is split while the divider is held");
    assert!(at_the_edge.1 < px(1.0), "the upper pane has no height left: {:?}", at_the_edge.1);
    let back = bounds(&mut shell, "editor-split-divider");
    assert!(f32::from(back.top() - divider.top()).abs() <= 1.0, "the divider is where it was: {back:?}, {divider:?}");
}

/// Covers SPLIT-016: a press on the divider changes nothing without a drag, however low a pane is, also when the pointer is reported again where it was.
#[test]
fn divider_when_the_pointer_does_not_move_should_leave_a_pane_without_height_as_it_is() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[("share", "1e-30")]);
    shell.draw();
    let divider = bounds(&mut shell, "editor-split-divider").center();

    // Act
    shell.window.simulate_mouse_down(divider, MouseButton::Left, Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_move(divider, Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_up(divider, MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(split_at(&shell.fixture, "/upperShare").as_f64(), Some(1e-30));
}

/// Covers SPLIT-015: when the context menu closes with the focus of its pane, the keyboard is in the text of the pane that got the focus.
#[test]
fn next_split_pane_when_the_context_menu_is_open_should_put_the_keyboard_in_the_text() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_lower = in_text_of(&mut shell, "editor-pane-lower");
    click(&mut shell, MouseButton::Right, in_lower);
    let was_open = is_context_menu_open(&shell.fixture);

    // Act
    shell.run(NEXT_PANE, &[]);
    shell.draw();
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    assert_eq!((was_open, is_context_menu_open(&shell.fixture)), (Some(true), Some(false)));
    assert_eq!(shell.fixture.text(), format!("typed {text}"), "typing goes to the caret of the upper pane");
}

/// Covers SPLIT-015: the list of the inheritance margin closes when its pane loses the focus, and the keyboard is in the text then.
#[test]
fn next_split_pane_when_the_list_of_the_inheritance_margin_is_open_should_close_it() {
    // Arrange
    let mut shell = split_with_inheritance().expect("the window can be opened");
    let opened = shell.fixture.run("editor.open-inheritance-menu", &[("line", "1")]);
    shell.draw();
    shell.draw();
    let was_open = (inheritance_list(&shell.fixture) != Value::Null, shell.window.debug_bounds("inheritance-menu").is_some());

    // Act
    shell.run(NEXT_PANE, &[]);
    shell.draw();
    let after = (inheritance_list(&shell.fixture), shell.window.debug_bounds("inheritance-menu"));
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    assert_eq!((opened, was_open), (CommandOutcome::Completed, (true, true)), "the list is open and drawn");
    assert_eq!(after, (Value::Null, None), "the list closed with the focus of its pane");
    assert!(shell.fixture.text().starts_with("typed line 1\n"), "typing goes to the text: {:?}", shell.fixture.text().lines().next());
}

/// Covers SPLIT-015: a click in the other pane while the context menu is open closes the menu, gives that pane the focus and puts its caret there. The right
/// button opens the menu of that pane in the same way.
#[test]
fn pane_when_clicked_while_the_context_menu_of_the_other_pane_is_open_should_close_it_and_get_the_caret() {
    for (case, button, is_open_after) in [("the left button", MouseButton::Left, false), ("the right button", MouseButton::Right, true)] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        let in_upper = in_text_of(&mut shell, "editor-pane-upper");
        let in_lower = bounds(&mut shell, "editor-pane-lower").center();
        click(&mut shell, MouseButton::Right, in_lower);
        let before = (is_context_menu_open(&shell.fixture), split_at(&shell.fixture, "/focusedPane"), caret_and_top(&shell.fixture, UPPER).0);

        // Act
        click(&mut shell, button, in_upper);

        // Assert
        assert_eq!(before, (Some(true), json!("lower"), Some(1)), "case: {case}");
        assert_eq!(is_context_menu_open(&shell.fixture), Some(is_open_after), "case: {case}");
        assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"), "case: {case}");
        assert!(caret_and_top(&shell.fixture, UPPER).0 > Some(1), "case: {case}: the caret is where the click was");
    }
}

/// Covers SPLIT-015: after a click that closed the context menu of the other pane, the keyboard is where the click put it: in the text of the clicked pane,
/// or in the menu that the right button opened there.
#[test]
fn pane_when_clicked_while_the_context_menu_of_the_other_pane_is_open_should_have_the_keyboard() {
    for (case, button, is_typed) in [("the left button", MouseButton::Left, true), ("the right button", MouseButton::Right, false)] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        let in_upper = in_text_of(&mut shell, "editor-pane-upper");
        let in_lower = bounds(&mut shell, "editor-pane-lower").center();
        click(&mut shell, MouseButton::Right, in_lower);
        click(&mut shell, button, in_upper);

        // Act
        shell.window.simulate_input("typed");
        shell.window.simulate_keystrokes("escape");
        shell.draw();

        // Assert
        assert_eq!(shell.fixture.text().contains("typed"), is_typed, "case: {case}");
        assert_eq!(is_context_menu_open(&shell.fixture), Some(false), "case: {case}: Esc closed the menu that had the keyboard");
    }
}

/// Covers SPLIT-013 and SPLIT-015: a click in the bottom bar of the other pane, while the context menu is open, closes the menu and gives that pane the focus,
/// whose caret stays; one on the divider only closes the menu.
#[test]
fn pane_when_its_bottom_bar_is_clicked_while_the_context_menu_of_the_other_pane_is_open_should_get_the_focus() {
    for (case, is_on_divider, focused) in [("the bottom bar", false, "upper"), ("the divider", true, "lower")] {
        // Arrange
        let mut shell = split_with_two_carets(false).expect("the window can be opened");
        let divider = bounds(&mut shell, "editor-split-divider");
        let in_lower = bounds(&mut shell, "editor-pane-lower").center();
        click(&mut shell, MouseButton::Right, in_lower);
        let was_open = is_context_menu_open(&shell.fixture);
        // At the left, where the menu is not.
        let place = point(divider.left() + px(20.0), if is_on_divider { divider.center().y } else { divider.top() - px(8.0) });

        // Act
        click(&mut shell, MouseButton::Left, place);

        // Assert
        assert_eq!((was_open, is_context_menu_open(&shell.fixture)), (Some(true), Some(false)), "case: {case}");
        assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!(focused), "case: {case}");
        assert_eq!(caret_and_top(&shell.fixture, UPPER).0, Some(7), "case: {case}: the caret of the upper pane stays");
    }
}

/// Covers SPLIT-015 and EDCTX-005: a click in the pane whose context menu is open only closes the menu, as in an editor that is one pane.
#[test]
fn pane_when_clicked_while_its_own_context_menu_is_open_should_only_close_it() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let (in_lower, center) = (in_text_of(&mut shell, "editor-pane-lower"), bounds(&mut shell, "editor-pane-lower").center());
    click(&mut shell, MouseButton::Right, center);
    let before = (is_context_menu_open(&shell.fixture), caret_and_top(&shell.fixture, LOWER));

    // Act
    click(&mut shell, MouseButton::Left, in_lower);

    // Assert
    assert_eq!(before.0, Some(true));
    assert_eq!(is_context_menu_open(&shell.fixture), Some(false));
    assert_eq!(caret_and_top(&shell.fixture, LOWER), before.1, "the caret stays where the menu was opened");
}

/// Covers SPLIT-015: a click in the other pane while the list of the inheritance margin is open closes the list and puts the caret there.
#[test]
fn pane_when_clicked_while_the_inheritance_list_of_the_other_pane_is_open_should_close_it_and_get_the_caret() {
    // Arrange
    let mut shell = split_with_inheritance().expect("the window can be opened");
    let in_upper = in_text_of(&mut shell, "editor-pane-upper");
    shell.run("editor.open-inheritance-menu", &[("line", "1")]);
    shell.draw();
    let was_open = shell.window.debug_bounds("inheritance-menu").is_some();

    // Act
    click(&mut shell, MouseButton::Left, in_upper);

    // Assert
    assert!(was_open, "the list of the lower pane is drawn");
    assert_eq!(inheritance_list(&shell.fixture), Value::Null);
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
    assert!(caret_and_top(&shell.fixture, UPPER).0 > Some(1), "the caret is where the click was");
}

/// Covers SPLIT-015 and SYNTAX-008: the lines that either pane shows are colored by meaning before the rest of the text, those of the pane with the focus
/// first, and nothing is asked for twice.
#[test]
fn insert_text_when_the_panes_show_different_lines_should_color_the_lines_of_both_panes_first() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "notes\n").expect("the window can be opened");
    let service = Arc::new(FakeLanguageService::default());
    shell.fixture.classify_csharp_semantically_with(&service);
    let text = numbered_lines(20_000);
    shell.fixture.open("Lines.cs", &text).expect("the file can be opened");
    shell.draw();
    shell.run(SPLIT, &[]);
    shell.draw();
    scroll_down_over(&mut shell, "editor-pane-lower", 14_998.0);
    put_caret_on_line(&mut shell, &text, 15_000);
    shell.draw();
    shell.fixture.wait_for_whole_semantic_classification(&service);
    let known = service.classify_calls().len();

    // Act
    let outcome = shell.fixture.run("editor.insert-text", &[("text", "x")]);
    shell.draw();
    shell.fixture.wait_for_whole_semantic_classification(&service);
    // Assert
    let asked: Vec<Range<usize>> = service.classify_calls().into_iter().skip(known).map(|(_, _, range)| range.start.get()..range.end.get()).collect();
    let (first, second) = (asked.first().cloned().unwrap_or_default(), asked.get(1).cloned().unwrap_or_default());
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(first.contains(&line_range(&text, 15_000).start), "the lines of the lower pane, which has the focus, come first: {asked:?}");
    assert!(second.start == 0 && second.end < line_range(&text, 200).start, "then the lines of the upper pane, and no more: {asked:?}");
    let mut starts: Vec<usize> = asked.iter().map(|range| range.start).collect();
    starts.sort_unstable();
    starts.dedup();
    assert_eq!(starts.len(), asked.len(), "nothing is asked for twice: {asked:?}");
}
