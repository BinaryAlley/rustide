//! Integration tests for [`MenuPopup`] and [`MenuStrip`], drawn in a headless window.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, KeyDownEvent, Keystroke, Modifiers, MouseButton, TestAppContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, MenuChoice, MenuPopup, MenuPopupEvent, MenuStrip, PressBeside, StatusMessage, TopLevelMenu, set_submenu_icon,
};

/// Registers the commands the test menus use.
fn register_commands(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register(app, Command::new(CommandId::new("test.open"), "Open").with_shortcut("Ctrl+O").with_icon("folder-open"), None)?;
    CommandDispatcher::register(app, Command::new(CommandId::new("test.paste"), "Paste").with_shortcut("Ctrl+V"), None)
}

/// Returns a menu with every kind of row.
fn items() -> Vec<MenuItem> {
    vec![
        MenuItem::Command(CommandId::new("test.open")),
        MenuItem::Separator,
        MenuItem::DisabledCommand(CommandId::new("test.paste")),
        MenuItem::Submenu { label: "More", items: vec![MenuItem::Command(CommandId::new("test.open"))] },
        MenuItem::Submenu { label: "Empty", items: Vec::new() },
        MenuItem::Command(CommandId::new("test.unregistered")),
    ]
}

/// Returns the vertical middle of the row at `index` among rows of `item_rows` items and `separator_rows`
/// separators before it, for a menu whose top is at `top`.
fn row_middle(top: f32, item_rows: u16, separator_rows: u16) -> gpui::Pixels {
    let metrics = Theme::dark().metrics;
    px(top
        + 3.0
        + f32::from(item_rows) * metrics.menu_row_height.get()
        + f32::from(separator_rows) * metrics.menu_separator_height.get()
        + metrics.menu_row_height.get() / 2.0)
}

#[test]
fn render_when_a_command_row_is_clicked_should_run_it_and_close() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();

    // Act
    window.simulate_mouse_move(point(px(80.0), row_middle(10.0, 2, 1)), None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(point(px(80.0), row_middle(10.0, 0, 0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed]);
    assert_eq!(window.update(|_, app| StatusMessage::text(app)).as_ref(), "Open is not available in Rustide yet.");
}

/// Covers SENEST-006: a row that only informs runs nothing and leaves the menu open, and the arrow keys pass over it.
#[test]
fn render_when_a_row_only_informs_should_do_nothing_on_a_click_and_be_passed_over_by_the_keys() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let informing = MenuCommandRow::new(CommandId::new("test.paste")).with_label("Active").informing();
    let rows = vec![MenuItem::CommandRow(informing), MenuItem::Command(CommandId::new("test.open"))];
    let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows, point(px(10.0), px(10.0)), window, popup_context));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();
    let status_before = window.update(|_, app| StatusMessage::text(app)).to_string();

    // Act
    window.simulate_click(point(px(80.0), row_middle(10.0, 0, 0)), Modifiers::none());
    window.run_until_parked();
    let after_click = (events.borrow().len(), window.update(|_, app| StatusMessage::text(app)).to_string());
    window.simulate_keystrokes("down enter");
    window.run_until_parked();

    // Assert
    assert_eq!(after_click, (0, status_before), "the menu is open and nothing ran");
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed]);
    assert_eq!(window.update(|_, app| StatusMessage::text(app)).as_ref(), "Open is not available in Rustide yet.", "the second row was chosen");
}

/// Covers NOTDONE-007: the row of a submenu whose feature has nothing to offer has its arrow, does not open, and the keys pass over it.
#[test]
fn render_when_a_submenu_of_a_feature_has_no_rows_should_dim_it_and_not_open_it() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let rows = vec![MenuItem::submenu_of_feature("Git", Vec::new()), MenuItem::Command(CommandId::new("test.open"))];
    let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows, point(px(10.0), px(10.0)), window, popup_context));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();

    // Act
    let arrow = window.debug_bounds("submenu-arrow-dimmed").is_some();
    window.simulate_mouse_move(point(px(80.0), row_middle(10.0, 0, 0)), None, Modifiers::none());
    window.simulate_click(point(px(80.0), row_middle(10.0, 0, 0)), Modifiers::none());
    window.run_until_parked();
    let after_click = (events.borrow().len(), window.debug_bounds("menu-1").is_some());
    window.simulate_keystrokes("down enter");
    window.run_until_parked();

    // Assert
    assert!(arrow, "the row has a dimmed arrow");
    assert!(window.debug_bounds("submenu-arrow-not-implemented").is_none(), "nothing is marked as not implemented");
    assert_eq!(after_click, (0, false), "the menu is still open, without a submenu");
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed], "the keys went to the command below");
}

/// Covers NOTDONE-002 and NOTDONE-007: the row of a submenu for which nobody gives rows is marked as not implemented and not dimmed, and does not open either.
#[test]
fn render_when_nobody_gives_a_submenu_rows_should_mark_it_and_not_open_it() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let rows = vec![MenuItem::Submenu { label: "Git", items: Vec::new() }, MenuItem::Command(CommandId::new("test.open"))];
    let (_, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows, point(px(10.0), px(10.0)), window, popup_context));
    window.run_until_parked();

    // Act
    window.simulate_mouse_move(point(px(80.0), row_middle(10.0, 0, 0)), None, Modifiers::none());
    window.simulate_click(point(px(80.0), row_middle(10.0, 0, 0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(window.debug_bounds("submenu-arrow-not-implemented").is_some(), "the row is marked");
    assert!(window.debug_bounds("submenu-arrow-dimmed").is_none(), "the row is not dimmed");
    assert!(window.debug_bounds("menu-1").is_none(), "no submenu opened");
}

/// Covers NOTDONE-002: a submenu whose rows are all not implemented is marked and opens all the same, and shows them marked too.
#[test]
fn render_when_all_rows_of_a_submenu_are_not_implemented_should_mark_it_and_open_it() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let rows = vec![MenuItem::Submenu { label: "More", items: vec![MenuItem::Command(CommandId::new("test.open"))] }];
    let (_, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows, point(px(10.0), px(10.0)), window, popup_context));
    window.run_until_parked();

    // Act
    let is_marked = window.debug_bounds("submenu-arrow-not-implemented").is_some();
    window.simulate_mouse_move(point(px(80.0), row_middle(10.0, 0, 0)), None, Modifiers::none());
    window.simulate_click(point(px(80.0), row_middle(10.0, 0, 0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(is_marked, "the row is marked");
    assert!(window.debug_bounds("menu-1").is_some() && window.debug_bounds("menu-1-row-0").is_some(), "the submenu shows its row");
}

#[test]
fn render_when_clicked_outside_should_close() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();

    // Act
    window.simulate_mouse_down(point(px(900.0), px(700.0)), MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed]);
}

/// Covers SPLIT-015: a press beside a menu that hands it on reaches the owner of the menu, with its button and its place, after the menu gave the focus back.
#[test]
fn handing_on_when_pressed_beside_the_menu_should_close_it_and_then_tell_its_owner() {
    for button in [MouseButton::Left, MouseButton::Right] {
        // Arrange
        let mut context = TestAppContext::single();
        context.update(register_commands).expect("the ids are new");
        let previous_focus = context.update(|app| app.focus_handle());
        let opener_focus = previous_focus.clone();
        let presses = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&presses);
        let owner = PressBeside::new(move |event, window, _| recorded.borrow_mut().push((event.button, event.position, previous_focus.is_focused(window))));
        let (_popup, window) = context.add_window_view(move |window, popup_context| {
            window.focus(&opener_focus, popup_context);
            MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context).handing_on(owner)
        });
        window.run_until_parked();
        let (inside, beside) = (point(px(80.0), row_middle(10.0, 1, 1)), point(px(900.0), px(700.0)));

        // Act
        window.simulate_mouse_down(inside, button, Modifiers::none());
        window.simulate_mouse_down(beside, button, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!(presses.borrow().as_slice(), [(button, beside, true)], "only the press beside the menu");
    }
}

#[test]
fn render_when_strip_menus_are_clicked_should_open_close_or_report_an_empty_menu() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let menus = vec![TopLevelMenu { label: "File", items: items() }, TopLevelMenu { label: "Edit", items: Vec::new() }];
    let (strip, window) = context.add_window_view(|_, strip_context| MenuStrip::new(menus, strip_context));
    window.run_until_parked();
    let middle = window.update(|window, _| window.viewport_size().height / 2.0);
    let file = point(px(20.0), middle);

    // Act
    window.simulate_click(file, Modifiers::none());
    window.run_until_parked();
    let opened = window.update(|_, app| format!("{:?}", strip.read(app)));
    window.simulate_click(file, Modifiers::none());
    window.run_until_parked();
    let closed = window.update(|_, app| format!("{:?}", strip.read(app)));
    window.simulate_click(point(px(60.0), middle), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(opened.contains("open_menu: Some(0)"), "strip: {opened}");
    assert!(closed.contains("open_menu: None"), "strip: {closed}");
    assert_eq!(window.update(|_, app| StatusMessage::text(app)).as_ref(), "The Edit menu has no items in Rustide yet.");
}

#[test]
fn render_when_escape_is_pressed_should_close_and_give_the_focus_back() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let previous_focus = context.update(|app| app.focus_handle());
    let opener_focus = previous_focus.clone();
    let (popup, window) = context.add_window_view(move |window, popup_context| {
        window.focus(&opener_focus, popup_context);
        MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context)
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();
    let focused_while_open = window.update(|window, _| previous_focus.is_focused(window));

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert!(!focused_while_open);
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed]);
    assert!(window.update(|window, _| previous_focus.is_focused(window)));
}

/// Covers FINDFILES-003: the list of a box is at least as wide as the box, and wider when a label needs it.
#[test]
fn of_box_when_the_labels_are_short_should_make_the_list_as_wide_as_the_box() {
    let width_of = |label: &'static str, box_width: f32| {
        let mut context = TestAppContext::single();
        let (_, window) = context.add_window_view(move |window, popup_context| {
            let choice = MenuChoice { label: label.into(), is_checked: false, command: CommandId::new("test.open"), arguments: CommandArguments::default() };
            MenuPopup::with_choices(vec![choice], point(px(10.0), px(10.0)), window, popup_context).of_box(px(box_width), "test-list-row")
        });
        window.run_until_parked();
        assert!(window.debug_bounds("test-list-row-0").is_some(), "the row does not have the name of the box");
        window.debug_bounds("menu-0").map(|bounds| bounds.size.width)
    };

    // Act
    let [as_wide, wider] = [width_of("one", 400.0), width_of("a label that does not fit into the box", 60.0)];

    // Assert
    assert_eq!(as_wide, Some(px(400.0)));
    assert!(wider > Some(px(60.0)), "{wider:?}");
}

/// Covers QUICKFIND-056 and NAVHIST-013: in a menu the arrow keys go over the rows that do something and no others, and Enter takes the row.
#[test]
fn simulate_keystrokes_when_arrow_keys_are_pressed_should_go_to_the_rows_that_work() {
    let cases = [
        ("down enter", Some("Open is not available in Rustide yet.")),
        ("up up up up enter", Some("Open is not available in Rustide yet.")),
        ("down down enter down enter", Some("Open is not available in Rustide yet.")),
        ("enter", None),
    ];
    for (keys, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        context.update(register_commands).expect("the ids are new");
        let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context));
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
        window.run_until_parked();
        let before = window.update(|_, app| StatusMessage::text(app));

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        let message = window.update(|_, app| StatusMessage::text(app));
        assert_eq!(message.as_ref(), expected.unwrap_or_else(|| before.as_ref()), "{keys}");
        assert_eq!(events.borrow().len(), usize::from(expected.is_some()), "{keys}");
    }
}

/// Covers QUICKACT-018: the row with the wanted arguments is selected, also in a submenu, which opens, and not one that is disabled or not there.
#[test]
fn select_row_when_the_owner_asks_for_a_row_should_select_only_one_that_is_available() {
    let row = |place: &str| MenuCommandRow::new(CommandId::new("test.open")).with_argument("place", place);
    let rows = vec![
        MenuItem::CommandRow(row("first")),
        MenuItem::Separator,
        MenuItem::CommandRow(row("disabled").available_when(false)),
        MenuItem::CommandRow(row("parent").with_children(vec![MenuItem::CommandRow(row("other")), MenuItem::CommandRow(row("child"))])),
    ];
    for (wanted, is_selected, selected) in
        [("first", true, Some("first")), ("child", true, Some("child")), ("parent", true, None), ("disabled", false, None), ("nowhere", false, None)]
    {
        // Arrange
        let mut context = TestAppContext::single();
        context.update(register_commands).expect("the ids are new");
        let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows.clone(), point(px(10.0), px(10.0)), window, popup_context));
        window.run_until_parked();

        // Act
        let outcome = popup.update(window, |menu, menu_context| menu.select_row(|arguments| arguments.get("place") == Some(wanted), menu_context));
        window.run_until_parked();

        // Assert
        let now = window.update(|_, app| popup.read(app).selected_arguments().and_then(|arguments| arguments.get("place")).map(str::to_owned));
        assert_eq!((outcome, now.as_deref()), (is_selected, selected), "wanted: {wanted}");
        assert_eq!(window.debug_bounds("menu-1").is_some(), wanted == "child", "wanted: {wanted}");
    }
}

/// Covers QUICKFIND-056: a list of choices, as in Find in Files, begins at the row that is chosen now, and a row out of view is scrolled to.
#[test]
fn simulate_keystrokes_when_a_list_of_choices_is_open_should_go_on_from_the_checked_row() {
    for (checked, keys, expected) in
        [(None, "down enter", 0), (Some(2), "down enter", 3), (Some(2), "enter", 2), (Some(2), "up up up up enter", 0), (None, "up enter", 99)]
    {
        // Arrange
        let mut context = TestAppContext::single();
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let noted = Rc::clone(&chosen);
        let parameters: &[CommandParameter] = &[CommandParameter { name: "row", description: "", kind: ParameterKind::Text, is_required: true }];
        let choose: CommandHandler = Rc::new(move |arguments, _| {
            noted.borrow_mut().push(arguments.get("row").unwrap_or_default().to_owned());
            Ok(())
        });
        context
            .update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.choose"), "Choose").with_parameters(parameters), Some(choose)))
            .expect("the id is new");
        let choices = (0..100).map(|row: usize| MenuChoice {
            label: format!("Row {row}").into(),
            is_checked: checked == Some(row),
            command: CommandId::new("test.choose"),
            arguments: CommandArguments::default().with("row", row.to_string()),
        });
        let choices = choices.collect();
        let (_, window) = context.add_window_view(|window, popup_context| MenuPopup::with_choices(choices, point(px(10.0), px(10.0)), window, popup_context));
        window.run_until_parked();
        let (moves, _) = keys.rsplit_once(' ').unwrap_or_default();

        // Act
        if !moves.is_empty() {
            window.simulate_keystrokes(moves);
        }
        let row: &'static str = Box::leak(format!("menu-choice-{expected}").into_boxed_str());
        let is_in_view = window.debug_bounds(row).is_some();
        window.simulate_keystrokes("enter");

        // Assert
        assert!(is_in_view, "{checked:?}, {keys}: the row is out of view");
        assert_eq!(chosen.borrow().as_slice(), [expected.to_string()], "{checked:?}, {keys}");
    }
}

/// Covers FINDFILES-084: in the list of a box Tab and Shift+Tab take the row that Enter would take, or none, close the list, and go on to what is around the
/// box. In a menu, and in a list that belongs to no box, they do nothing.
#[test]
fn simulate_keystrokes_when_tab_is_pressed_should_leave_only_the_list_of_a_box() {
    for (is_of_box, keys, expected) in
        [(true, "down tab", (1, 1)), (true, "down shift-tab", (1, 1)), (true, "tab", (0, 1)), (false, "down tab", (0, 0)), (false, "shift-tab", (0, 0))]
    {
        // Arrange
        let mut context = TestAppContext::single();
        let chosen = Rc::new(RefCell::new(0));
        let counted = Rc::clone(&chosen);
        let choose: CommandHandler = Rc::new(move |_, _| {
            *counted.borrow_mut() += 1;
            Ok(())
        });
        context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.choose"), "Choose"), Some(choose))).expect("the id is new");
        let choice = MenuChoice { label: "Row".into(), is_checked: false, command: CommandId::new("test.choose"), arguments: CommandArguments::default() };
        let (popup, window) = context.add_window_view(|window, popup_context| {
            let list = MenuPopup::with_choices(vec![choice], point(px(10.0), px(10.0)), window, popup_context);
            if is_of_box { list.of_box(px(100.0), "test-list-row") } else { list }
        });
        let events = Rc::new(RefCell::new(0));
        let recorded = Rc::clone(&events);
        window.update(|_, app| app.subscribe(&popup, move |_, _: &MenuPopupEvent, _| *recorded.borrow_mut() += 1).detach());
        window.run_until_parked();

        // Act
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        assert_eq!((*chosen.borrow(), *events.borrow()), expected, "in the list of a box: {is_of_box}, {keys}");
    }
}

/// Covers FINDFILES-082: a list beside a text leaves the focus there. The keys that its owner gives it go over its rows, and Enter without a marked row closes
/// it and is left to the text, as are all keys that mean nothing to the list.
#[test]
fn press_key_when_the_list_is_beside_a_text_should_take_only_its_own_keys() {
    for (marked, key, has_done_its_work, expected) in [
        (None, "enter", false, (0, 1)),
        (Some(0), "enter", true, (1, 1)),
        (None, "down", true, (0, 0)),
        (Some(0), "x", false, (0, 0)),
        (Some(0), "tab", false, (1, 1)),
    ] {
        // Arrange
        let mut context = TestAppContext::single();
        let chosen = Rc::new(RefCell::new(0));
        let counted = Rc::clone(&chosen);
        let choose: CommandHandler = Rc::new(move |_, _| {
            *counted.borrow_mut() += 1;
            Ok(())
        });
        context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.choose"), "Choose"), Some(choose))).expect("the id is new");
        let choice = MenuChoice { label: "Row".into(), is_checked: false, command: CommandId::new("test.choose"), arguments: CommandArguments::default() };
        let (popup, window) = context.add_window_view(|window, popup_context| {
            MenuPopup::beside_text(vec![choice], point(px(10.0), px(10.0)), window, popup_context).of_box(px(100.0), "test-list-row")
        });
        let events = Rc::new(RefCell::new(0));
        let recorded = Rc::clone(&events);
        window.update(|_, app| app.subscribe(&popup, move |_, _: &MenuPopupEvent, _| *recorded.borrow_mut() += 1).detach());
        let takes_the_focus = window.update(|shown, app| shown.focused(app).is_some());
        let event = KeyDownEvent { keystroke: Keystroke::parse(key).expect("the key exists"), is_held: false, prefer_character_input: false };

        // Act
        let is_done = window.update(|shown, app| {
            popup.update(app, |list, list_context| {
                list.mark_row(marked, list_context);
                list.press_key(&event, shown, list_context)
            })
        });
        window.run_until_parked();

        // Assert
        assert!(!takes_the_focus, "the list takes the focus");
        assert_eq!((is_done, (*chosen.borrow(), *events.borrow())), (has_done_its_work, expected), "{key} with {marked:?} marked");
    }
}

/// Covers MENUBAR-056 and MENUBAR-010: the icon of a row that opens a submenu is drawn in its row, in the same column as the icon of a command's row, in a
/// menu and in a submenu of it.
#[test]
fn render_when_a_submenu_row_has_an_icon_should_draw_it_in_the_icon_column() {
    let nested = MenuItem::Submenu { label: "Outer", items: items() };
    for (case, rows, keys, row) in [("in a menu", items(), None, "menu-0-row-4"), ("in a submenu", vec![nested], Some("down enter"), "menu-1-row-4")] {
        // Arrange
        let mut context = TestAppContext::single();
        context.update(register_commands).expect("the ids are new");
        context.update(|app| set_submenu_icon(app, "Empty", "gear"));

        // Act
        let (_, window) = context.add_window_view(|window, popup_context| MenuPopup::new(rows, point(px(10.0), px(10.0)), window, popup_context));
        window.run_until_parked();
        if let Some(keys) = keys {
            window.simulate_keystrokes(keys);
            window.run_until_parked();
        }

        // Assert
        let row_bounds = window.debug_bounds(row).expect("the row is drawn");
        let icon = window.debug_bounds("icon-gear").expect("the row has its icon");
        let command_icon = window.debug_bounds("icon-folder-open").expect("the row of the command has its icon");
        assert!(row_bounds.contains(&icon.center()), "{case}: {icon:?} is not in {row_bounds:?}");
        assert_eq!((icon.left(), icon.size), (command_icon.left(), command_icon.size), "{case}");
    }
}

/// Covers TESTEXP-113: a menu that a command closes tells its owner so, like one that the user closes.
#[test]
fn dismiss_when_called_by_the_owner_should_tell_that_the_menu_was_closed() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let (popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(items(), point(px(10.0), px(10.0)), window, popup_context));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&popup, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();

    // Act
    window.update(|drawn, app| popup.update(app, |menu, menu_context| menu.dismiss(drawn, menu_context)));
    window.run_until_parked();

    // Assert
    assert_eq!(events.borrow().as_slice(), [MenuPopupEvent::Dismissed]);
}
