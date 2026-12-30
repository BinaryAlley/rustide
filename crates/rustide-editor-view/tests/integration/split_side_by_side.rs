//! Integration tests for an editor that is split side by side (specs/editor/split-editor.md, SPLIT-026 to SPLIT-038): first by command, as automation uses it,
//! then with the pointer in a window.

use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    split_editor::{bounds, drag, shell_with_navigation_bar},
    text_surface_shell::{SurfaceShell, line_range, numbered_lines},
};

/// Window > Split and Window > Split Side by Side.
const SPLIT: &str = "window.split-editor";

/// Window > Remove Split.
const REMOVE_SPLIT: &str = "window.remove-split";

/// The command that moves the divider.
const MOVE_SPLIT: &str = "window.move-split";

/// The command that goes to the next pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// The arguments that split side by side.
const SIDE_BY_SIDE: (&str, &str) = ("direction", "side-by-side");

/// The button in the bottom bar.
const BUTTON: &str = "editor-side-split-button";

/// The button in the navigation bar.
const STACKED_BUTTON: &str = "navigation-split-button";

/// The divider.
const DIVIDER: &str = "editor-split-divider";

/// The left pane.
const LEFT: &str = "editor-pane-left";

/// The right pane.
const RIGHT: &str = "editor-pane-right";

/// Returns the split of the active document, or `null`.
fn split(fixture: &EditorFixture) -> Value {
    fixture.state().get("split").cloned().unwrap_or(Value::Null)
}

/// Returns the number at `pointer` of the split.
fn number(fixture: &EditorFixture, pointer: &str) -> Option<f64> {
    split(fixture).pointer(pointer).and_then(Value::as_f64)
}

/// Puts the caret at `offset`.
fn put_caret(fixture: &EditorFixture, offset: usize) {
    let offset = offset.to_string();
    fixture.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
}

/// Returns `place` moved to the right by `distance` pixels.
fn beside(place: Point<Pixels>, distance: f32) -> Point<Pixels> {
    point(place.x + px(distance), place.y)
}

/// Double-clicks at `position` in the window of `shell`.
fn double_click(shell: &mut SurfaceShell, position: Point<Pixels>) {
    let modifiers = Modifiers::none();
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 2, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 2 });
    shell.draw();
    shell.draw();
}

/// Opens a window with `text` that is split side by side.
///
/// # Errors
///
/// Returns why the window could not be opened.
fn split_shell(text: &str) -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("notes.txt", text)?;
    shell.run(SPLIT, &[SIDE_BY_SIDE]);
    shell.draw();
    Ok(shell)
}

/// Covers SPLIT-026, SPLIT-029, SPLIT-035 and SPLIT-036.
#[test]
fn split_editor_when_the_direction_is_side_by_side_should_add_a_right_pane_and_keep_the_editor_as_the_left_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(200);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    put_caret(&fixture, line_range(&text, 8).start);
    for _ in 0..3 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let before = fixture.state();

    // Act
    let outcome = fixture.run(SPLIT, &[SIDE_BY_SIDE]);

    // Assert
    let split = split(&fixture);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&split["direction"], &split["leftShare"], &split["focusedPane"]), (&json!("side-by-side"), &json!(0.5), &json!("left")), "{split}");
    assert_eq!(split.get("upperShare"), None, "{split}");
    let [left, right] = [&split["panes"][0], &split["panes"][1]];
    assert_eq!((&left["pane"], &left["isFocused"], &right["pane"], &right["isFocused"]), (&json!("left"), &json!(true), &json!("right"), &json!(false)));
    assert_eq!((&left["caret"], &left["firstVisibleLine"]), (&before["caret"], &before["firstVisibleLine"]), "{left}");
    let top_line = &before["firstVisibleLine"];
    assert_eq!((&right["firstVisibleLine"], &right["caret"]), (top_line, &json!({ "line": top_line, "character": 1 })), "{right}");
    assert_eq!(fixture.state()["caret"], before["caret"], "the document's caret is that of the pane with the focus");
}

/// Covers SPLIT-035: without a direction, and with that of today's button, the command does what it did.
#[test]
fn split_editor_when_the_direction_is_left_out_or_stacked_should_make_an_upper_and_a_lower_pane() {
    for arguments in [&[("share", "0.25")][..], &[("share", "0.25"), ("direction", "stacked")]] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");

        // Act
        let outcome = fixture.run(SPLIT, arguments);

        // Assert
        let split = split(&fixture);
        assert_eq!(outcome, CommandOutcome::Completed, "{arguments:?}");
        let told = (&split["direction"], &split["upperShare"], &split["focusedPane"], split.get("leftShare"));
        assert_eq!(told, (&json!("stacked"), &json!(0.25), &json!("lower"), None), "{arguments:?}");
    }
}

/// Covers SPLIT-033 and SPLIT-035: what does not fit the split is refused and changes nothing.
#[test]
fn split_commands_when_they_do_not_fit_the_split_should_fail_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one two\n").expect("the file can be opened");
    let fails = |id: &'static str, arguments: &[(&str, &str)]| matches!(fixture.run(id, arguments), CommandOutcome::Failed { .. });
    let wrong_directions = ["", "sideways", "Side-By-Side"].map(|direction| fails(SPLIT, &[("direction", direction)]));
    let still_one_pane = split(&fixture);
    fixture.run(SPLIT, &[SIDE_BY_SIDE]);
    let before = split(&fixture);

    // Act
    let again = [&[][..], &[SIDE_BY_SIDE], &[("direction", "stacked")]].map(|arguments| fails(SPLIT, arguments));
    let wrong_panes = ["upper", "lower", "middle"].map(|pane| fails(REMOVE_SPLIT, &[("keep", pane)]));
    let wrong_target = fails("editor.move-selection", &[("offset", "0"), ("pane", "upper")]);
    let after = split(&fixture);
    fixture.run(REMOVE_SPLIT, &[]);
    fixture.run(SPLIT, &[]);
    let wrong_when_stacked = ["left", "right"].map(|pane| fails(REMOVE_SPLIT, &[("keep", pane)]));

    // Assert
    assert_eq!((wrong_directions, still_one_pane), ([true; 3], Value::Null));
    assert_eq!((again, wrong_panes, wrong_target, wrong_when_stacked), ([true; 3], [true; 3], true, [true; 2]));
    assert_eq!(after, before);
    assert_eq!(split(&fixture)["direction"], json!("stacked"), "after the split was removed the editor can be split the other way");
}

/// Covers SPLIT-026 with SPLIT-010, SPLIT-012, SPLIT-014 and SPLIT-022: both panes show the one text, each with its own caret and zoom.
#[test]
fn panes_when_side_by_side_should_share_the_text_and_have_carets_and_zoom_of_their_own() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one\ntwo\n").expect("the file can be opened");
    put_caret(&fixture, 4);
    fixture.run(SPLIT, &[SIDE_BY_SIDE]);

    // Act
    fixture.run(NEXT_PANE, &[]);
    fixture.run("editor.insert-text", &[("text", "zero\n")]);
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let in_right = split(&fixture);
    fixture.run(NEXT_PANE, &[]);
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(in_right["focusedPane"], json!("right"));
    assert_eq!((&in_right["panes"][0]["caret"]["line"], &in_right["panes"][1]["caret"]["line"]), (&json!(3), &json!(2)), "{in_right}");
    assert_eq!((&in_right["panes"][0]["zoomPercent"], &in_right["panes"][1]["zoomPercent"]), (&json!(100), &json!(150)), "{in_right}");
    assert_eq!(fixture.text(), "one\ntwo\n", "the left pane takes back what was typed in the right one");
}

/// Covers SPLIT-018 and SPLIT-035: the pane with the focus stays, or the one that is named.
#[test]
fn remove_split_when_side_by_side_should_keep_the_pane_with_the_focus_or_the_one_named() {
    for (arguments, expected_line) in [(&[][..], 8), (&[("keep", "left")], 8), (&[("keep", "right")], 1)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let text = numbered_lines(50);
        fixture.open("notes.txt", &text).expect("the file can be opened");
        put_caret(&fixture, line_range(&text, 8).start);
        fixture.run(SPLIT, &[SIDE_BY_SIDE]);

        // Act
        let outcome = fixture.run(REMOVE_SPLIT, arguments);

        // Assert
        assert_eq!((outcome, split(&fixture)), (CommandOutcome::Completed, Value::Null), "{arguments:?}");
        assert_eq!(fixture.state()["caret"]["line"], json!(expected_line), "{arguments:?}");
    }
}

/// Covers TEXTDRAG-040 and SPLIT-035: text can be moved to a pane by its name.
#[test]
fn move_selection_when_the_right_pane_is_named_should_give_it_the_text_and_the_focus() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one two three").expect("the file can be opened");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "4")]);
    fixture.run(SPLIT, &[SIDE_BY_SIDE]);

    // Act
    let outcome = fixture.run("editor.move-selection", &[("offset", "8"), ("pane", "right")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((fixture.text().as_str(), &split(&fixture)["focusedPane"]), ("two one three", &json!("right")));
}

/// Covers SPLIT-034: the row in the Window menu splits side by side, and Remove Split takes the place of both rows.
#[test]
fn window_menu_when_the_editor_is_one_pane_should_list_split_side_by_side_below_split() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let rows = || {
        let menus = fixture.context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
        let window = menus.as_array().and_then(|all| all.iter().find(|menu| menu["label"] == json!("Window"))).cloned().unwrap_or_default();
        let labels = window["rows"].as_array().cloned().unwrap_or_default().into_iter().map_while(|row| row["label"].as_str().map(str::to_owned));
        labels.collect::<Vec<String>>()
    };
    fixture.open("notes.txt", "one\n").expect("the file can be opened");
    let in_one_pane = rows();

    // Act
    fixture.run(SPLIT, &[SIDE_BY_SIDE]);

    // Assert
    assert_eq!(in_one_pane, ["New Window", "Split", "Split Side by Side"]);
    assert_eq!(rows(), ["New Window", "Remove Split"]);
}

/// Covers SPLIT-030 and SPLIT-033: the panes are beside each other with the divider between them, below the navigation bar, whose boxes stay where they are,
/// and neither button is shown.
#[test]
fn split_editor_when_drawn_side_by_side_should_put_the_divider_between_a_left_and_a_right_pane() {
    // Arrange
    let mut shell = shell_with_navigation_bar().expect("the window can be opened");
    let bar = bounds(&mut shell, "navigation-bar");
    let buttons_before = [BUTTON, STACKED_BUTTON].map(|button| shell.window.debug_bounds(button).is_some());

    // Act
    shell.run(SPLIT, &[SIDE_BY_SIDE]);
    shell.draw();

    // Assert
    let [left, divider, right] = [LEFT, DIVIDER, RIGHT].map(|part| bounds(&mut shell, part));
    assert_eq!((left.left(), right.right()), (bar.left(), bar.right()), "the panes fill the width of the editor");
    assert_eq!((left.right(), divider.right()), (divider.left(), right.left()), "{left:?}, {divider:?}, {right:?}");
    assert_eq!((left.top(), divider.top(), right.top()), (bar.bottom(), bar.bottom(), bar.bottom()));
    assert_eq!((left.bottom(), right.bottom()), (divider.bottom(), divider.bottom()));
    assert_eq!(f32::from(divider.size.width), Theme::dark().metrics.splitter_width.get());
    assert!(f32::from(left.size.width - right.size.width).abs() <= 1.0, "two halves: {left:?}, {right:?}");
    assert_eq!(bounds(&mut shell, "navigation-bar"), bar, "the navigation bar is there once and stays");
    assert_eq!(buttons_before, [true; 2]);
    assert_eq!([BUTTON, STACKED_BUTTON].map(|button| shell.window.debug_bounds(button)), [None; 2]);
}

/// Covers SPLIT-027 and SPLIT-033: the button is at the right end of the bottom bar, also without a horizontal scroll bar, and not while the editor is stacked.
#[test]
fn side_split_button_when_the_editor_is_one_pane_should_be_at_the_right_end_of_the_bottom_bar() {
    for (case, text, has_scroll_bar) in [("all lines fit", "one\n".to_owned(), false), ("a long line", "x".repeat(1_000), true)] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");

        // Act
        let [button, bar, line_ending] = [BUTTON, "editor-bottom-bar", "editor-line-ending"].map(|part| bounds(&mut shell, part));
        let scroll_bar = shell.window.debug_bounds("editor-horizontal-scroll-bar");
        shell.run(SPLIT, &[]);
        shell.draw();

        // Assert
        assert_eq!(scroll_bar.is_some(), has_scroll_bar, "case: {case}");
        assert_eq!((button.right(), button.top(), button.bottom()), (bar.right(), bar.top(), bar.bottom()), "case: {case}");
        assert!(button.size.width > px(0.0) && button.left() >= line_ending.right(), "case: {case}: {button:?}, {line_ending:?}");
        assert!(scroll_bar.is_none_or(|place| place.right() <= button.left()), "case: {case}: {scroll_bar:?}");
        assert_eq!(shell.window.debug_bounds(BUTTON), None, "case: {case}: an upper and a lower pane have none");
    }
}

/// Covers SPLIT-027: the button says what it does.
#[test]
fn side_split_button_when_the_pointer_rests_on_it_should_show_a_tooltip() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "one\n").expect("the window can be opened");
    let button = bounds(&mut shell, BUTTON);

    // Act
    shell.window.simulate_mouse_move(button.center(), None, Modifiers::none());
    shell.fixture.context.executor().advance_clock(Duration::from_secs(2));
    shell.draw();

    // Assert
    assert!(shell.window.debug_bounds("tooltip").is_some(), "a tooltip shows over the button at {button:?}");
}

/// Covers SPLIT-028 and SPLIT-029: a single click does nothing, a double click makes two halves, and typing goes on in the editor as it was.
#[test]
fn side_split_button_when_double_clicked_should_make_two_halves_and_keep_the_keyboard_in_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "line\n").expect("the window can be opened");
    let button = bounds(&mut shell, BUTTON).center();
    shell.window.simulate_input("before ");
    shell.draw();
    shell.window.simulate_click(button, Modifiers::none());
    shell.draw();
    let after_click = split(&shell.fixture);

    // Act
    double_click(&mut shell, button);
    shell.window.simulate_input("after ");
    shell.draw();

    // Assert
    let [left, right] = [LEFT, RIGHT].map(|pane| bounds(&mut shell, pane));
    assert_eq!(after_click, Value::Null);
    assert!(left.size.width > px(0.0) && f32::from(left.size.width - right.size.width).abs() <= 1.0, "{left:?}, {right:?}");
    assert_eq!(split(&shell.fixture)["focusedPane"], json!("left"));
    assert_eq!(shell.fixture.text(), "before after line\n");
}

/// Covers SPLIT-028: a drag to the left splits the editor, and the divider follows the pointer until it is let go.
#[test]
fn side_split_button_when_dragged_to_the_left_should_split_the_editor_where_it_is_let_go() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    let button = bounds(&mut shell, BUTTON).center();

    // Act
    drag(&mut shell, button, &[beside(button, -2.0)], false);
    let after_a_small_move = split(&shell.fixture);
    let mut dividers = Vec::new();
    for distance in [-200.0, -300.0] {
        shell.window.simulate_mouse_move(beside(button, distance), Some(MouseButton::Left), Modifiers::none());
        shell.draw();
        dividers.push((distance, bounds(&mut shell, DIVIDER)));
    }
    shell.window.simulate_mouse_up(beside(button, -300.0), MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(after_a_small_move, Value::Null, "a press that hardly moves is no drag");
    for (distance, divider) in &dividers {
        let pointer = beside(button, *distance).x;
        assert!(divider.left() <= pointer && pointer <= divider.right(), "distance: {distance}: {divider:?}");
    }
    assert_eq!(dividers.last().map(|(_, divider)| *divider), shell.window.debug_bounds(DIVIDER), "the split stays when the button is let go");
    assert_eq!(split(&shell.fixture)["focusedPane"], json!("left"));
}

/// Covers SPLIT-028 and SPLIT-032: a drag of the button or of the divider that ends at an edge leaves one pane, the one with the focus.
#[test]
fn drag_when_it_ends_at_the_left_or_right_edge_should_leave_the_pane_with_the_focus() {
    for (case, is_split_before, distance) in [
        ("the button, right", false, 5_000.0),
        ("the button, left", false, -5_000.0),
        ("the divider, left", true, -5_000.0),
        ("the divider, right", true, 5_000.0),
    ] {
        // Arrange
        let text = numbered_lines(200);
        let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
        put_caret(&shell.fixture, line_range(&text, 8).start);
        if is_split_before {
            shell.run(SPLIT, &[SIDE_BY_SIDE]);
        }
        shell.draw();
        let from = bounds(&mut shell, if is_split_before { DIVIDER } else { BUTTON }).center();

        // Act
        drag(&mut shell, from, &[beside(from, -30.0), beside(from, distance)], true);

        // Assert
        let state = shell.fixture.state();
        assert_eq!((&state["split"], &state["caret"]["line"]), (&Value::Null, &json!(8)), "case: {case}");
        assert_eq!(shell.window.debug_bounds(DIVIDER), None, "case: {case}");
        assert!(shell.window.debug_bounds(BUTTON).is_some(), "case: {case}: the button is there again");
    }
}

/// Covers SPLIT-031: the divider follows the pointer, and the share is the left pane's.
#[test]
fn divider_when_dragged_sideways_should_follow_the_pointer() {
    // Arrange
    let mut shell = split_shell(&numbered_lines(200)).expect("the window can be opened");
    let divider = bounds(&mut shell, DIVIDER);

    // Act
    drag(&mut shell, divider.center(), &[beside(divider.center(), 100.0)], true);

    // Assert
    let moved = bounds(&mut shell, DIVIDER);
    assert!(f32::from(moved.left() - divider.left() - px(100.0)).abs() <= 1.0, "{moved:?} from {divider:?}");
    assert!(number(&shell.fixture, "/leftShare").is_some_and(|share| share > 0.5));
}

/// Covers SPLIT-031: the pane that gets narrower keeps the column of its caret in view, and is at the beginning of the lines again when it gets wider.
#[test]
fn move_split_when_the_caret_would_go_out_of_view_should_scroll_sideways_and_back() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &"x".repeat(1_000)).expect("the window can be opened");
    shell.run(SPLIT, &[SIDE_BY_SIDE, ("share", "0.8")]);
    put_caret(&shell.fixture, 40);
    shell.draw();
    let scrolled = |drawn: &SurfaceShell| number(&drawn.fixture, "/panes/0/scrollLeft");
    let at_first = scrolled(&shell);

    // Act
    shell.run(MOVE_SPLIT, &[("share", "0.2")]);
    let narrow = scrolled(&shell);
    shell.run(MOVE_SPLIT, &[("share", "0.8")]);
    let wide_again = scrolled(&shell);
    shell.run(MOVE_SPLIT, &[("share", "0.2")]);
    shell.run(REMOVE_SPLIT, &[]);

    // Assert
    assert_eq!((at_first, wide_again), (Some(0.0), Some(0.0)));
    assert!(narrow.is_some_and(|columns| columns > 0.0 && columns <= 40.0), "the caret is in view: {narrow:?}");
    assert_eq!(shell.fixture.state()["scrollLeft"].as_f64(), Some(0.0), "the pane that stays is at the beginning of the lines too");
}

/// Covers SPLIT-011: the wheel scrolls the pane under the pointer, and the focus stays.
#[test]
fn pane_when_the_wheel_turns_over_the_right_one_should_scroll_alone() {
    // Arrange
    let mut shell = split_shell(&numbered_lines(200)).expect("the window can be opened");
    let position = bounds(&mut shell, RIGHT).center();

    // Act
    shell.window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(point(0.0, -3.0)), ..ScrollEvent::default() });
    shell.draw();

    // Assert
    let tops = ["/panes/0/firstVisibleLine", "/panes/1/firstVisibleLine"].map(|pane| number(&shell.fixture, pane));
    assert_eq!(tops[0], Some(1.0));
    assert!(tops[1] > tops[0], "{tops:?}");
    assert_eq!(split(&shell.fixture)["focusedPane"], json!("left"));
}

/// Covers SPLIT-037: at no width does the length of the text decide which items the bottom bar has.
#[test]
fn bottom_bar_when_the_text_gets_longer_should_keep_its_items() {
    // Arrange
    let mut short = SurfaceShell::new("notes.txt", "one\n").expect("the window can be opened");
    let mut long = SurfaceShell::new("notes.txt", &format!("one\n{}", "x".repeat(1_500))).expect("the window can be opened");

    for width in (10_u8..=50).map(|tens| f32::from(tens) * 10.0) {
        // Act
        let [of_short, of_long] = [&mut short, &mut long].map(|shell| {
            shell.window.simulate_resize(size(px(width), px(600.0)));
            shell.draw();
            ["editor-line-ending", "editor-indentation", "editor-zoom-box"].map(|item| shell.window.debug_bounds(item).is_some())
        });

        // Assert
        assert_eq!(of_short, of_long, "at a width of {width}");
    }
}

/// Covers SPLIT-037: while the window gets narrower the items of the bottom bar go one by one in the order of the spec; the caret position and the button stay.
#[test]
fn bottom_bar_when_the_window_gets_narrower_should_leave_out_whole_items_in_order() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    let mut seen: Vec<[bool; 5]> = Vec::new();

    // Act
    for width in (10_u8..=80).rev().map(|tens| px(f32::from(tens) * 10.0)) {
        shell.window.simulate_resize(size(width, px(600.0)));
        shell.draw();
        let items =
            ["editor-line-ending", "editor-indentation", "editor-zoom-box", "editor-caret-position", BUTTON].map(|item| shell.window.debug_bounds(item));
        let shown: Vec<_> = items.iter().flatten().collect();
        assert!(shown.iter().all(|item| item.right() <= width), "at a width of {width:?}: {items:?}");
        seen.push(items.map(|item| item.is_some()));
    }
    seen.dedup();

    // Assert
    assert_eq!(seen, [[true; 5], [false, true, true, true, true], [false, false, true, true, true], [false, false, false, true, true]]);
}
