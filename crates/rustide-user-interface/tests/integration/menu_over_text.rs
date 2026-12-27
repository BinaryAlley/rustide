//! Integration tests for a [`MenuPopup`] that has opened at the caret of a text, drawn in a headless window (specs/editor/quick-actions.md).

use std::{cell::RefCell, rc::Rc};

use gpui::{App, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px};
use rustide_commands::{Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{CommandDispatcher, MenuPopup, menu_rows_state};
use serde_json::{Value, json};

/// The command of the rows.
const CHOOSE: CommandId = CommandId::new("test.choose");

/// What happened: the rows that ran and the texts that were typed.
type Happened = Rc<RefCell<Vec<String>>>;

/// Returns a row called `label`, which runs [`CHOOSE`] or opens a submenu with `children`.
fn row(label: &str, children: Vec<MenuItem>) -> MenuItem {
    MenuItem::CommandRow(MenuCommandRow::new(CHOOSE).with_own_label(label.to_owned()).with_argument("row", label).with_children(children))
}

/// Returns a menu with a line in it and a submenu.
fn rows() -> Vec<MenuItem> {
    vec![
        row("first", Vec::new()),
        MenuItem::Separator,
        row("more", vec![row("inner first", Vec::new()), row("inner last", Vec::new())]),
        row("last", Vec::new()),
    ]
}

/// Registers [`CHOOSE`], which records its row in `happened`.
#[expect(clippy::expect_used, reason = "the command is registered once")]
fn register(happened: &Happened, app: &mut App) {
    const PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "row", description: "The row.", kind: ParameterKind::Text, is_required: true }];
    let recorded = Rc::clone(happened);
    let run = move |arguments: &rustide_commands::CommandArguments, _: &mut App| {
        recorded.borrow_mut().push(arguments.get("row").unwrap_or_default().to_owned());
        Ok(())
    };
    CommandDispatcher::register(app, Command::new(CHOOSE, "Choose").with_parameters(PARAMETERS), Some(Rc::new(run))).expect("the id is new");
}

/// Opens a menu with `items` below a line that begins at `line_top`, and returns the window with what happens in it.
fn open(context: &mut TestAppContext, items: Vec<MenuItem>, line_top: Pixels) -> (VisualTestContext, Happened) {
    let happened = Happened::default();
    context.update(|app| register(&happened, app));
    let typed = Rc::clone(&happened);
    let (_, window) = context.add_window_view(move |window, popup_context| {
        let below = point(px(10.0), line_top + px(20.0));
        let type_text = move |text: &str, _: &mut gpui::Window, _: &mut App| typed.borrow_mut().push(format!("typed {text}"));
        MenuPopup::new(items, below, window, popup_context).over_text(line_top, type_text, popup_context)
    });
    window.run_until_parked();
    (window.clone(), happened)
}

/// Covers QUICKACT-007 and QUICKACT-009: the first row is selected, the keys go round at the ends, and Right, Left, Enter and Esc open and close a submenu.
#[test]
fn simulate_keystrokes_when_the_menu_is_over_a_text_should_go_round_and_through_submenus() {
    let cases: [(&str, &[&str]); 11] = [
        ("enter", &["first"]),
        ("up enter", &["last"]),
        ("down down down enter", &["first"]),
        ("down right enter", &["inner first"]),
        ("down enter up enter", &["inner last"]),
        ("down right left enter down enter", &["inner last"]),
        ("down right escape up enter", &["first"]),
        ("left enter", &["first"]),
        ("right enter", &["first"]),
        ("down right escape escape", &[]),
        ("down x", &["typed x"]),
    ];
    for (keys, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (mut window, happened) = open(&mut context, rows(), px(100.0));

        // Act
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        assert_eq!(happened.borrow().as_slice(), expected, "keys: {keys}");
    }
}

/// Covers QUICKACT-009: a shortcut is no character that is typed.
#[test]
fn simulate_keystrokes_when_a_key_types_nothing_should_leave_the_menu_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, happened) = open(&mut context, rows(), px(100.0));

    // Act
    window.simulate_keystrokes("ctrl-k f5 down up enter");
    window.run_until_parked();

    // Assert
    assert_eq!(happened.borrow().as_slice(), ["first"]);
}

/// Covers QUICKACT-006 and QUICKACT-007: a row with a submenu opens it under the pointer, and a click there runs the row that was clicked.
#[test]
fn simulate_click_when_a_submenu_is_open_should_run_its_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, happened) = open(&mut context, rows(), px(100.0));
    let parent = window.debug_bounds("menu-0-row-2").map_or_default(|bounds| bounds.center());

    // Act
    window.simulate_mouse_move(parent, None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(parent, Modifiers::none());
    window.run_until_parked();
    let after_parent = happened.borrow().len();
    let inner = window.debug_bounds("menu-1-row-1").map_or_default(|bounds| bounds.center());
    window.simulate_click(inner, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((after_parent, happened.borrow().as_slice()), (0, ["inner last".to_owned()].as_slice()));
}

/// Covers the measurements of QUICKACT-007: a menu over a text has no column for icons, and its rows and its groups are closer together than those of others.
#[test]
fn over_text_when_drawn_should_be_smaller_than_another_menu() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| register(&Happened::default(), app));
    let place = point(px(10.0), px(120.0));
    let (_, other) = context.add_window_view(move |window, popup_context| MenuPopup::new(rows(), place, window, popup_context));
    other.run_until_parked();
    let bounds_of = |window: &mut VisualTestContext| ["menu-0", "menu-0-row-0"].map(|name| window.debug_bounds(name).unwrap_or_default().size);
    let [other_menu, other_row] = bounds_of(&mut other.clone());
    let mut over_context = TestAppContext::single();

    // Act
    let (mut window, _) = open(&mut over_context, rows(), px(100.0));

    // Assert
    let [menu, row] = bounds_of(&mut window);
    assert!(menu.width > px(0.0) && menu.width + px(20.0) < other_menu.width, "{menu:?} beside {other_menu:?}");
    assert!(row.height < other_row.height && other_menu.height - menu.height > (other_row.height - row.height) * 3.0, "{menu:?} beside {other_menu:?}");
}

/// Covers the edge case of a menu that is taller than the room below it: it opens above the line when all of it fits there, and scrolls when it fits nowhere.
#[test]
fn over_text_when_there_is_no_room_below_should_open_above_or_scroll() {
    let many = |count: u32| (0..count).map(|number| row(&format!("row {number}"), Vec::new())).collect::<Vec<_>>();
    let mut context = TestAppContext::single();
    let height = context.add_empty_window().update(|window, _| window.viewport_size().height);
    let cases = [("below", 4, px(100.0)), ("above", 4, height - px(30.0)), ("neither", 200, px(100.0))];
    for (case, count, line_top) in cases {
        // Arrange
        let mut case_context = TestAppContext::single();
        let (mut window, happened) = open(&mut case_context, many(count), line_top);

        // Act
        let menu = window.debug_bounds("menu-0").unwrap_or_default();
        window.simulate_keystrokes("up");
        window.run_until_parked();
        window.update(|drawn, _| drawn.refresh());
        window.run_until_parked();
        let last: &'static str = if count == 4 { "menu-0-row-3" } else { "menu-0-row-199" };
        let last_row = window.debug_bounds(last).unwrap_or_default();
        window.simulate_click(last_row.center(), Modifiers::none());
        window.run_until_parked();

        // Assert
        let covers_line = menu.top() < line_top + px(20.0) && line_top < menu.bottom();
        assert!(!covers_line, "case: {case}, {menu:?} covers the line at {line_top:?}");
        assert_eq!(menu.top() > line_top, case != "above", "case: {case}, {menu:?}");
        assert!(menu.top() >= px(0.0) && menu.bottom() <= height, "case: {case}, {menu:?}");
        assert!(menu.top() < last_row.top() && last_row.bottom() <= menu.bottom(), "case: {case}, {last_row:?} is in {menu:?}");
        assert_eq!(happened.borrow().as_slice(), [format!("row {}", count - 1)], "case: {case}");
    }
}

/// Covers QUICKACT-018: the state of a row lists its submenu.
#[test]
fn menu_rows_state_when_a_row_has_a_submenu_should_list_its_rows() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register(&Happened::default(), app));

    // Act
    let state = context.read(|app| menu_rows_state(&rows(), app));

    // Assert
    let labels = |path: &str| -> Vec<Value> {
        state.pointer(path).and_then(Value::as_array).into_iter().flatten().map(|found| found.get("label").cloned().unwrap_or_default()).collect()
    };
    assert_eq!(labels(""), [json!("first"), Value::Null, json!("more"), json!("last")]);
    assert_eq!(labels("/2/rows"), [json!("inner first"), json!("inner last")]);
    assert_eq!(state.pointer("/0/rows"), None);
}
