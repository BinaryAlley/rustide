//! Integration tests for [`MenuPopup`] and [`MenuStrip`], drawn in a headless window.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, Modifiers, MouseButton, TestAppContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, MenuChoice, MenuPopup, MenuPopupEvent, MenuStrip, StatusMessage, TopLevelMenu};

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

#[test]
fn render_when_strip_menus_are_clicked_should_open_close_or_report_an_empty_menu() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_commands).expect("the ids are new");
    let menus = vec![TopLevelMenu { label: "File", items: items() }, TopLevelMenu { label: "Edit", items: Vec::new() }];
    let (strip, window) = context.add_window_view(|_, _| MenuStrip::new(menus));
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
