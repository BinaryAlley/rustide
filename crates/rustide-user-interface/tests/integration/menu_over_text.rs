//! Integration tests for a [`MenuPopup`] that has opened at the caret of a text, drawn in a headless window (specs/editor/quick-actions.md).

use std::{cell::RefCell, rc::Rc};

use gpui::{App, Entity, InteractiveElement as _, IntoElement as _, Modifiers, Pixels, Styled as _, TestAppContext, VisualTestContext, div, point, px};
use rustide_commands::{Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{CommandDispatcher, MenuPopup, MenuSide, menu_rows_state};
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
    let (_, window, happened) = open_popup(context, items, line_top);
    (window, happened)
}

/// Does what [`open`] does and returns the popup too.
fn open_popup(context: &mut TestAppContext, items: Vec<MenuItem>, line_top: Pixels) -> (Entity<MenuPopup>, VisualTestContext, Happened) {
    let happened = Happened::default();
    context.update(|app| register(&happened, app));
    let typed = Rc::clone(&happened);
    let (popup, window) = context.add_window_view(move |window, popup_context| {
        let below = point(px(10.0), line_top + px(20.0));
        let type_text = move |text: &str, _: &mut gpui::Window, _: &mut App| typed.borrow_mut().push(format!("typed {text}"));
        MenuPopup::new(items, below, window, popup_context).over_text(line_top, type_text, popup_context)
    });
    window.run_until_parked();
    (popup, window.clone(), happened)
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

/// Covers MENUBAR-060 and MENUBAR-062: in a menu with a title the access key of a row chooses it, and any other character does nothing. The title stands above
/// the menu, which is as wide as such a menu is at least.
#[test]
fn with_title_when_a_character_is_typed_should_only_choose_a_row() {
    for (keys, expected) in [("2", vec!["2: last"]), ("x 3 enter", vec!["1: first"]), ("up enter", vec!["2: last"])] {
        // Arrange
        let mut context = TestAppContext::single();
        let happened = Happened::default();
        context.update(|app| register(&happened, app));
        let numbered = [('1', "1: first"), ('2', "2: last")].map(|(key, label)| {
            MenuItem::CommandRow(MenuCommandRow::new(CHOOSE).with_own_label(label.to_owned()).with_argument("row", label).with_access_key(key))
        });
        let typed = Rc::clone(&happened);
        let (_, window) = context.add_window_view(move |window, popup_context| {
            let type_text = move |text: &str, _: &mut gpui::Window, _: &mut App| typed.borrow_mut().push(format!("typed {text}"));
            let popup = MenuPopup::new(numbered.to_vec(), point(px(10.0), px(120.0)), window, popup_context);
            popup.over_text(px(100.0), type_text, popup_context).with_title("Numbers")
        });
        window.run_until_parked();
        let (title, menu) = (window.debug_bounds("menu-title"), window.debug_bounds("menu-0"));

        // Act
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        let (title, menu) = (title.expect("the title is drawn"), menu.expect("the menu is drawn"));
        assert!(title.top() >= px(120.0) && title.top() < menu.top() && title.right() < menu.right(), "{title:?}, {menu:?}");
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

/// Covers the measurements of QUICKACT-007: the text of a row stands in the middle of it, so that the ground of the next one does not cut its lower end off.
#[test]
fn over_text_when_drawn_should_have_its_text_in_the_middle_of_the_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, _) = open(&mut context, rows(), px(100.0));

    // Act
    let [row, label] = ["menu-0-row-0", "menu-0-label-0"].map(|name| window.debug_bounds(name).unwrap_or_default());

    // Assert
    assert!(row.size.height > px(0.0) && (row.center().y - label.center().y).abs() <= px(1.0), "{label:?} in {row:?}");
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

/// Returns the argument of the selected row of `popup`.
fn selected(popup: &Entity<MenuPopup>, window: &mut VisualTestContext) -> Option<String> {
    popup.read_with(window, |menu, _| menu.selected_arguments().and_then(|arguments| arguments.get("row")).map(str::to_owned))
}

/// What the tests find the box beside the menu by.
const SIDE: &str = "test-side";

/// Puts a box beside the selected row of `popup`, whose link records itself in `happened` and which records whether the keys are at its link.
fn put_side(popup: &Entity<MenuPopup>, window: &mut VisualTestContext, happened: &Happened) -> Rc<RefCell<bool>> {
    let (opened, is_at_link) = (Rc::clone(happened), Rc::new(RefCell::new(false)));
    let marked = Rc::clone(&is_at_link);
    let side = MenuSide::new(move |_, is_marked, _, _| {
        marked.replace(is_marked);
        div().w(px(200.0)).h(px(90.0)).debug_selector(|| SIDE.to_owned()).into_any_element()
    });
    let side = side.with_link(move |_| opened.borrow_mut().push("link".to_owned()));
    popup.update(window, |menu, context| menu.set_side(Some(side), context));
    window.run_until_parked();
    is_at_link
}

/// Lets `window` draw everything again.
fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
}

/// Covers QUICKACT-010: which row is selected is known, none for one that opens a submenu.
#[test]
fn selected_arguments_when_the_keys_go_through_the_menu_should_be_those_of_the_row() {
    let cases = [("", Some("first")), ("down", None), ("down down", Some("last")), ("down right", Some("inner first")), ("down right left", None)];
    for (keys, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (popup, mut window, _) = open_popup(&mut context, rows(), px(100.0));

        // Act
        if !keys.is_empty() {
            window.simulate_keystrokes(keys);
        }

        // Assert
        assert_eq!(selected(&popup, &mut window).as_deref(), expected, "keys: {keys}");
    }
}

/// Covers QUICKACT-010: the row stays selected when the pointer leaves it, so that the pointer can go to what is beside it.
#[test]
fn selected_arguments_when_the_pointer_leaves_the_row_should_stay() {
    // Arrange
    let mut context = TestAppContext::single();
    let (popup, mut window, _) = open_popup(&mut context, rows(), px(100.0));
    let row = window.debug_bounds("menu-0-row-3").unwrap_or_default().center();

    // Act
    window.simulate_mouse_move(row, None, Modifiers::none());
    draw(&mut window);
    let under_pointer = selected(&popup, &mut window);
    window.simulate_mouse_move(row + point(px(400.0), px(200.0)), None, Modifiers::none());
    draw(&mut window);

    // Assert
    assert_eq!((under_pointer.as_deref(), selected(&popup, &mut window).as_deref()), (Some("last"), Some("last")));
}

/// Covers QUICKACT-010: the box begins at the right edge of the menu, or of the submenu, and at the height of its first row, whichever row is selected, and
/// moves up as far as it has to. The row has an arrow.
#[test]
fn set_side_when_a_row_is_selected_should_draw_the_box_beside_its_menu() {
    let mut context = TestAppContext::single();
    let height = context.add_empty_window().update(|window, _| window.viewport_size().height);
    let low = height - px(95.0);
    let cases: [(&str, &str, &'static str, &'static str, Pixels); 4] = [
        ("the first row", "", "menu-0", "menu-0-row-0", px(100.0)),
        ("another row", "up", "menu-0", "menu-0-row-0", px(100.0)),
        ("a submenu", "down right", "menu-1", "menu-1-row-0", px(100.0)),
        ("low in the window", "", "menu-0", "menu-0-row-0", low),
    ];
    for (case, keys, menu, first_row, line_top) in cases {
        // Arrange
        let mut case_context = TestAppContext::single();
        let (popup, mut window, happened) = open_popup(&mut case_context, rows(), line_top);
        if !keys.is_empty() {
            window.simulate_keystrokes(keys);
        }
        let had_arrow = window.debug_bounds("menu-side-arrow").is_some();

        // Act
        put_side(&popup, &mut window, &happened);
        draw(&mut window);

        // Assert
        let side = window.debug_bounds(SIDE).unwrap_or_default();
        let [menu, first_row] = [menu, first_row].map(|name| window.debug_bounds(name).unwrap_or_default());
        assert!((side.left() - menu.right()).abs() <= px(1.0), "case: {case}, {side:?} beside {menu:?}");
        assert!(side.bottom() <= height, "case: {case}, {side:?}");
        assert_eq!((side.top() - first_row.top()).abs() <= px(1.0), line_top != low, "case: {case}, {side:?} at {first_row:?}");
        assert!(!had_arrow, "case: {case}");
        let arrow = window.debug_bounds("menu-side-arrow").unwrap_or_default();
        assert!(arrow.size.width > px(0.0) && arrow.right() <= menu.right(), "case: {case}, {arrow:?} in {menu:?}");
    }
}

/// Covers QUICKACT-009 and QUICKACT-010: Right goes to the link and Left back, Enter opens the link or runs the row, and the box goes with another row.
#[test]
fn simulate_keystrokes_when_a_box_is_beside_the_row_should_reach_its_link() {
    let cases: [(&str, bool, bool, &[&str]); 6] = [
        ("right", true, true, &[]),
        ("right right", true, true, &[]),
        ("right left", true, false, &[]),
        ("down", false, false, &[]),
        ("right down", false, true, &[]),
        ("right left enter", true, false, &["first"]),
    ];
    for (keys, has_side, is_at_link, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (popup, mut window, happened) = open_popup(&mut context, rows(), px(100.0));
        let marked = put_side(&popup, &mut window, &happened);

        // Act
        window.simulate_keystrokes(keys);
        draw(&mut window);

        // Assert
        assert_eq!(window.debug_bounds(SIDE).is_some(), has_side, "keys: {keys}");
        assert_eq!(*marked.borrow(), is_at_link, "keys: {keys}");
        assert_eq!(happened.borrow().as_slice(), expected, "keys: {keys}");
    }
}

/// Covers QUICKACT-009: Enter at the link opens it and does not run the row. Without a link Right stays where it is.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_at_the_link_should_open_it() {
    for has_link in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let (popup, mut window, happened) = open_popup(&mut context, rows(), px(100.0));
        if has_link {
            put_side(&popup, &mut window, &happened);
        } else {
            let plain = MenuSide::new(|_, _, _, _| div().into_any_element());
            popup.update(&mut window, |menu, popup_context| menu.set_side(Some(plain), popup_context));
        }

        // Act
        window.simulate_keystrokes("right enter");
        window.run_until_parked();

        // Assert
        assert_eq!(happened.borrow().as_slice(), [if has_link { "link" } else { "first" }], "has a link: {has_link}");
    }
}

/// Covers QUICKACT-009 and QUICKACT-011: Right goes through the links of the box in order and stays at the last, Left goes back, and Enter opens the one that
/// the keys are at.
#[test]
fn simulate_keystrokes_when_the_box_has_several_links_should_go_through_them_in_order() {
    let cases: [(&str, Option<usize>, &[&str]); 6] = [
        ("right", Some(0), &[]),
        ("right right", Some(1), &[]),
        ("right right right", Some(1), &[]),
        ("right right left", Some(0), &[]),
        ("right right left left", None, &[]),
        ("right right enter", Some(1), &["second link"]),
    ];
    for (keys, expected_link, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (popup, mut window, happened) = open_popup(&mut context, rows(), px(100.0));
        let marked = Rc::new(RefCell::new(None));
        let (shown, first, second) = (Rc::clone(&marked), Rc::clone(&happened), Rc::clone(&happened));
        let side = MenuSide::of_links(move |_, link, _, _| {
            shown.replace(link);
            div().w(px(200.0)).h(px(90.0)).into_any_element()
        });
        let side = side.with_link(move |_| first.borrow_mut().push("first link".to_owned()));
        let side = side.with_link(move |_| second.borrow_mut().push("second link".to_owned()));
        popup.update(&mut window, |menu, popup_context| menu.set_side(Some(side), popup_context));

        // Act
        window.simulate_keystrokes(keys);
        draw(&mut window);

        // Assert
        assert_eq!(*marked.borrow(), expected_link, "keys: {keys}");
        assert_eq!(happened.borrow().as_slice(), expected, "keys: {keys}");
    }
}

/// Covers QUICKACT-010: a press in the box beside the menu does not close the menu.
#[test]
fn simulate_click_when_it_is_in_the_box_beside_the_menu_should_leave_the_menu_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let (popup, mut window, happened) = open_popup(&mut context, rows(), px(100.0));
    put_side(&popup, &mut window, &happened);
    let dismissed = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&dismissed);
    let _subscription = window.update(|_, app| app.subscribe(&popup, move |_, _: &rustide_user_interface::MenuPopupEvent, _| *counted.borrow_mut() += 1));
    let inside = window.debug_bounds(SIDE).unwrap_or_default().center();

    // Act
    window.simulate_click(inside, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(*dismissed.borrow(), 0);
}

/// Covers QUICKACT-010 and QUICKACT-027: other rows can take the place of those that show, as when one turns out not to be possible, and what is selected
/// stays.
#[test]
fn set_items_when_the_selected_row_is_not_available_any_more_should_not_run_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (popup, mut window, happened) = open_popup(&mut context, rows(), px(100.0));
    let unavailable = MenuCommandRow::new(CHOOSE).with_own_label("first".to_owned()).with_argument("row", "first").available_when(false);
    let mut items = rows();
    items[0] = MenuItem::CommandRow(unavailable);

    // Act
    popup.update(&mut window, |menu, popup_context| menu.set_items(items, popup_context));
    window.simulate_keystrokes("enter down down enter");
    window.run_until_parked();

    // Assert
    assert_eq!(happened.borrow().as_slice(), ["last"]);
}

/// Covers QUICKACT-007: the line between two groups begins where the text of the rows does.
#[test]
fn over_text_when_it_has_groups_should_begin_their_line_at_the_text() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut window, _) = open(&mut context, rows(), px(100.0));

    // Act
    let [line, label] = ["menu-0-line-1", "menu-0-label-0"].map(|name| window.debug_bounds(name).unwrap_or_default());

    // Assert
    assert!(line.size.width > px(0.0) && (line.left() - label.left()).abs() < px(0.5), "{line:?} and {label:?}");
}
