//! Unit tests for the toolbar's buttons and separators.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px,
};
use rustide_commands::{Command, CommandError, CommandId, MenuItem};
use rustide_theme::{LogicalPixels, Theme};
use serde_json::json;

use crate::{
    ActiveTheme, CommandDispatcher, CommandHandler, ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox, to_color,
    tool_window_toolbar, toolbar_state,
};

/// A toolbar with a drop-down box and a search box in a narrow room.
struct BoxToolbar {
    /// How wide the toolbar is.
    width: f32,
}

impl Render for BoxToolbar {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let items = vec![
            ToolbarItem::DropDownBox(ToolbarDropDownBox::new(CommandId::new("test.choose"), "Everything", "What to show", LogicalPixels::new(150.0))),
            ToolbarItem::SearchBox(ToolbarSearchBox::new(CommandId::new("test.search"), "Search", LogicalPixels::new(200.0))),
        ];
        div().w(px(self.width)).child(tool_window_toolbar(items, context))
    }
}

/// A wide toolbar that begins with a search box, which has a button behind it.
struct LeadingSearchBox;

impl Render for LeadingSearchBox {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let items = vec![
            ToolbarItem::SearchBox(ToolbarSearchBox::new(CommandId::new("test.search"), "Search", LogicalPixels::new(200.0)).in_its_place()),
            ToolbarItem::Button(ToolbarButton::new(CommandId::new("test.next"), "refresh", "Next")),
        ];
        div().w(px(600.0)).child(tool_window_toolbar(items, context))
    }
}

/// What a toolbar button is drawn in, such as a tool window, which is told of the presses that reach it.
struct ButtonOwner {
    /// The button.
    button: ToolbarButton,
    /// How many presses reached the owner.
    press_count: Rc<Cell<usize>>,
}

impl Render for ButtonOwner {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let press_count = Rc::clone(&self.press_count);
        div().flex().on_mouse_down(MouseButton::Left, move |_, _, _| press_count.set(press_count.get() + 1)).child(self.button.clone())
    }
}

/// A tool window with one control, which becomes the one that commands act on when it is pressed.
struct UsedWindow {
    /// The control.
    item: ToolbarItem,
    /// The tool window.
    tool_window: ToolWindowId,
    /// The one that commands act on.
    used: Rc<Cell<ToolWindowId>>,
}

impl Render for UsedWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let (used, tool_window) = (Rc::clone(&self.used), self.tool_window);
        div().flex().capture_any_mouse_down(move |_, _, _| used.set(tool_window)).child(self.item.clone())
    }
}

/// Covers FILECMD-041 and NOTDONE-006.
#[test]
fn toolbar_state_when_called_should_list_the_entries_in_order_with_whether_each_button_is_implemented_and_enabled() {
    // Arrange
    let context = TestAppContext::single();
    let implemented = CommandId::new("test.implemented");
    let not_implemented = CommandId::new("test.not-implemented");
    let disabled = CommandId::new("test.disabled");
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(implemented, "Implemented"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(disabled, "Disabled"), Some(handler))?;
            CommandDispatcher::set_enablement(app, disabled, Rc::new(|_| false));
            CommandDispatcher::register(app, Command::new(not_implemented, "Not Implemented").not_implemented(), None)
        })
        .expect("the ids are new");
    let items = [
        ToolbarItem::Button(ToolbarButton::new(implemented, "collapse-all", "Collapse All")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(not_implemented, "wrench", "Properties").with_drop_down()),
        ToolbarItem::Button(ToolbarButton::new(disabled, "collapse-all", "Forward")),
    ];

    // Act
    let state = context.read(|app| toolbar_state(&items, app));

    // Assert
    assert_eq!(
        state,
        json!([
            { "kind": "button", "command": "test.implemented", "label": "Implemented", "tooltip": "Collapse All", "isImplemented": true, "isEnabled": true },
            { "kind": "separator" },
            { "kind": "button", "command": "test.not-implemented", "label": "Not Implemented", "tooltip": "Properties", "isImplemented": false, "isEnabled": true },
            { "kind": "button", "command": "test.disabled", "label": "Disabled", "tooltip": "Forward", "isImplemented": true, "isEnabled": false },
        ])
    );
}

/// Covers GITBASE-104: a button can be disabled for what it stands at although its command could run, and never the other way round.
#[test]
fn available_when_called_should_disable_the_button_beside_what_its_command_says() {
    // Arrange
    let context = TestAppContext::single();
    let (enabled, disabled) = (CommandId::new("test.enabled"), CommandId::new("test.disabled"));
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(enabled, "Enabled"), Some(Rc::new(|_, _| Ok(()))))?;
            CommandDispatcher::register(app, Command::new(disabled, "Disabled"), Some(Rc::new(|_, _| Ok(()))))?;
            CommandDispatcher::set_enablement(app, disabled, Rc::new(|_| false));
            Ok::<_, CommandError>(())
        })
        .expect("the ids are new");
    let cases = [(enabled, true, true), (enabled, false, false), (disabled, true, false), (disabled, false, false)];

    for (command, is_available, expected) in cases {
        // Act
        let item = ToolbarItem::Button(ToolbarButton::new(command, "refresh", "Refresh").available_when(is_available));
        let state = context.read(|app| toolbar_state(&[item], app));

        // Assert
        assert_eq!(state.pointer("/0/isEnabled"), Some(&json!(expected)), "{command}, available: {is_available}");
    }
}

#[test]
fn toolbar_state_when_the_toolbar_is_empty_should_return_an_empty_list() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let state = context.read(|app| toolbar_state(&[], app));

    // Assert
    assert_eq!(state, json!([]));
}

#[test]
fn drop_down_command_when_the_button_is_a_split_button_should_return_the_command_of_its_drop_down_part() {
    // Arrange
    let command = CommandId::new("test.command");
    let list = CommandId::new("test.list");
    let cases = [
        ("a split button", ToolbarButton::new(command, "navigate-backward", "Back").with_drop_down_command(list), Some(list)),
        ("a button with a drop-down arrow", ToolbarButton::new(command, "wrench", "Properties").with_drop_down(), None),
        ("a plain button", ToolbarButton::new(command, "collapse-all", "Collapse All"), None),
    ];

    for (case, button, expected) in cases {
        // Act
        let drop_down = button.drop_down_command();

        // Assert
        assert_eq!(drop_down, expected, "case: {case}");
    }
}

/// Covers SETOOL-018: the button works as usual, and only whoever it is in is not told of the press, also while the button is disabled.
#[test]
fn keeping_focus_when_the_button_is_clicked_should_run_its_command_without_telling_its_owner() {
    let cases = [("an ordinary button", false, true, (1, 1)), ("one that keeps the focus", true, true, (1, 0)), ("a disabled one", true, false, (0, 0))];

    for (case, keeps_focus, is_enabled, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (run_count, press_count) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let handler_count = Rc::clone(&run_count);
        let handler: CommandHandler = Rc::new(move |_, _| {
            handler_count.set(handler_count.get() + 1);
            Ok(())
        });
        let command = CommandId::new("test.command");
        context.update(|app| {
            CommandDispatcher::register(app, Command::new(command, "Back"), Some(handler)).expect("the id is new");
            CommandDispatcher::set_enablement(app, command, Rc::new(move |_| is_enabled));
        });
        let plain = ToolbarButton::new(command, "navigate-backward", "Back");
        let button = if keeps_focus { plain.keeping_focus() } else { plain };
        let owner = ButtonOwner { button, press_count: Rc::clone(&press_count) };
        let (_view, window) = context.add_window_view(|_, _| owner);
        let position = window.debug_bounds("test.command-button").expect("the button is drawn").center();

        // Act
        window.simulate_click(position, Modifiers::none());

        // Assert
        assert_eq!((run_count.get(), press_count.get()), expected, "case: {case}");
    }
}

/// Covers ERRORLIST-062 and NOTDONE-006: every control is in the state with what it says, and whether it does something.
#[test]
fn toolbar_state_when_there_are_boxes_and_buttons_with_text_should_have_what_they_show() {
    // Arrange
    let context = TestAppContext::single();
    let implemented = CommandId::new("test.implemented");
    let later = CommandId::new("test.later");
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(implemented, "Implemented"), Some(Rc::new(|_, _| Ok(()))))?;
            CommandDispatcher::register(app, Command::new(later, "Later").not_implemented(), None)
        })
        .expect("the ids are new");
    let items = [
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(later, "Everything", "What to show", LogicalPixels::new(80.0))),
        ToolbarItem::Button(ToolbarButton::new(implemented, "error", "Show errors").with_text("3 Errors").checked(false)),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(later, "Search", LogicalPixels::new(80.0))),
    ];

    // Act
    let state = context.read(|app| toolbar_state(&items, app));

    // Assert
    assert_eq!(
        state,
        json!([
            {
                "kind": "dropDownBox", "command": "test.later", "label": "Later", "text": "Everything", "tooltip": "What to show", "isOpen": false,
                "isImplemented": false, "isEnabled": true
            },
            {
                "kind": "button", "command": "test.implemented", "label": "Implemented", "tooltip": "Show errors", "text": "3 Errors", "isChecked": false,
                "isImplemented": true, "isEnabled": true
            },
            { "kind": "searchBox", "command": "test.later", "text": "Search", "isImplemented": false, "isEnabled": true },
        ])
    );
}

/// Covers ERRORLIST-002 and NOTDONE-003: the boxes run their commands when they can, say nothing happened when they cannot, and only the search box shrinks.
#[test]
fn tool_window_toolbar_when_it_has_boxes_should_run_their_commands_and_shrink_the_search_box_only() {
    for (case, is_enabled, expected_runs) in [("enabled", true, 2), ("disabled", false, 0)] {
        // Arrange
        let mut context = TestAppContext::single();
        let run_count = Rc::new(Cell::new(0));
        context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            for command in [CommandId::new("test.choose"), CommandId::new("test.search")] {
                let counted = Rc::clone(&run_count);
                let handler: CommandHandler = Rc::new(move |_, _| {
                    counted.set(counted.get() + 1);
                    Ok(())
                });
                CommandDispatcher::register(app, Command::new(command, "Box"), Some(handler)).expect("the id is new");
                CommandDispatcher::set_enablement(app, command, Rc::new(move |_| is_enabled));
            }
        });
        let (toolbar, window) = context.add_window_view(|_, _| BoxToolbar { width: 600.0 });
        let bounds = |drawn: &mut VisualTestContext| ["test.choose-button", "test.search-button"].map(|selector| drawn.debug_bounds(selector));
        let wide = bounds(window);

        // Act
        for shown in wide.into_iter().flatten() {
            window.simulate_click(shown.center(), Modifiers::none());
        }
        toolbar.update(window, |narrow, view_context| {
            narrow.width = 260.0;
            view_context.notify();
        });
        window.run_until_parked();

        // Assert
        let [Some(choose), Some(search)] = wide else { panic!("both are drawn: {wide:?}") };
        let [Some(narrow_choose), Some(narrow_search)] = bounds(window) else { panic!("both are drawn") };
        assert_eq!(run_count.get(), expected_runs, "case: {case}");
        assert!(search.left() > choose.right(), "the search box is at the right end");
        assert_eq!(narrow_choose.size.width, choose.size.width);
        assert!(narrow_search.size.width < search.size.width && narrow_search.size.width > px(0.0), "{narrow_search:?} is narrower than {search:?}");
    }
}

/// Covers DEBUGRUN-111: a search box that is the first control of a toolbar stands at its left end when it is to stay in its place, with the next control right
/// behind it.
#[test]
fn in_its_place_when_the_search_box_is_the_first_control_should_leave_it_at_the_left() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));

    // Act
    let (_toolbar, window) = context.add_window_view(|_, _| LeadingSearchBox);
    let bounds = ["test.search-button", "test.next-button"].map(|selector| window.debug_bounds(selector));

    // Assert
    let [Some(search), Some(next)] = bounds else { panic!("both are drawn: {bounds:?}") };
    assert!(search.left() < search.size.width, "the box begins at the left: {search:?}");
    assert!(next.left() >= search.right() && next.left() - search.right() < next.size.width, "{next:?} is right behind {search:?}");
}

/// Covers NOTDONE-003: a box whose command does nothing yet is marked without being touched.
#[test]
fn tool_window_toolbar_when_the_commands_of_its_boxes_are_not_implemented_should_lay_the_wash_over_their_icons() {
    // Arrange
    let wash = to_color(Theme::dark().colors.not_implemented_icon_wash);
    let mut context = TestAppContext::single();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        for command in ["test.choose", "test.search"] {
            CommandDispatcher::register(app, Command::new(CommandId::new(command), "Box").not_implemented(), None).expect("the id is new");
        }
    });

    // Act
    let (_toolbar, window) = context.add_window_view(|_, _| BoxToolbar { width: 600.0 });
    window.run_until_parked();

    // Assert
    let quads = window.update(|drawn, _| drawn.painted_quads());
    assert_eq!(quads.iter().filter(|quad| quad.background.as_solid() == Some(wash)).count(), 2, "the arrow and the magnifier");
}

/// Covers FINDFILES-073 and NOTDONE-006: the controls say, and a click does, what is possible in the tool window that the toolbar belongs to. The click runs
/// the command because the press makes it act on that window before, as the owner does here.
#[test]
fn of_tool_window_when_the_command_acts_on_another_window_should_answer_for_its_own() {
    // Arrange
    let mut context = TestAppContext::single();
    let command = CommandId::new("test.command");
    let [own, other] = ["own", "other"].map(ToolWindowId::new);
    let (used, run_count) = (Rc::new(Cell::new(other)), Rc::new(Cell::new(0)));
    let (asked, counted) = (Rc::clone(&used), Rc::clone(&run_count));
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        let handler: CommandHandler = Rc::new(move |_, _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(command, "Refresh"), Some(handler)).expect("the id is new");
        CommandDispatcher::set_tool_window_enablement(app, command, Rc::new(move |tool_window, _| tool_window.unwrap_or_else(|| asked.get()) == own));
    });
    let width = LogicalPixels::new(100.0);
    let items = [
        ToolbarItem::Button(ToolbarButton::new(command, "refresh", "Refresh")),
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(command, "All", "Files", width)),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(command, "Search", width)),
        ToolbarItem::Separator,
    ];
    let enabled_in = |tool_window: ToolWindowId| {
        let owned: Vec<ToolbarItem> = items.iter().cloned().map(|item| item.of_tool_window(tool_window)).collect();
        let state = context.read(|app| toolbar_state(&owned, app));
        state.as_array().into_iter().flatten().map(|item| item["isEnabled"].as_bool()).collect::<Vec<_>>()
    };

    // Act
    let answers = [enabled_in(own), enabled_in(other)];
    let owner = UsedWindow { item: items[0].clone().of_tool_window(own), tool_window: own, used: Rc::clone(&used) };
    let (_view, window) = context.add_window_view(|_, _| owner);
    let position = window.debug_bounds("test.command-button").expect("the button is drawn").center();
    window.simulate_click(position, Modifiers::none());

    // Assert
    assert_eq!(answers, [[Some(true), Some(true), Some(true), None], [Some(false), Some(false), Some(false), None]]);
    assert_eq!((run_count.get(), used.get()), (1, own), "one click is enough");
}

/// Covers GITREMOTE-001, GITREMOTE-003 and NOTDONE-006: a button whose press opens a menu keeps its own command in the state and lists the rows under it.
#[test]
fn toolbar_state_when_a_button_opens_a_menu_should_keep_its_command_and_list_the_rows_under_it() {
    // Arrange
    let context = TestAppContext::single();
    let menu = CommandId::new("test.menu");
    let row = CommandId::new("test.row");
    let items = [ToolbarItem::Button(
        ToolbarButton::new(menu, "additional-operations", "Additional operations").with_menu(vec![MenuItem::Command(row), MenuItem::Separator]),
    )];

    // Act
    let state = context.read(|app| toolbar_state(&items, app));

    // Assert
    let button = state.get(0).cloned().unwrap_or_default();
    assert_eq!(button.get("command"), Some(&json!("test.menu")));
    assert_eq!(button.get("isImplemented"), Some(&json!(false)));
    assert_eq!(button.pointer("/dropDown/command"), Some(&json!("test.menu")));
    assert_eq!(button.pointer("/dropDown/isOpen"), Some(&json!(false)));
    assert_eq!(button.pointer("/dropDown/rows/0/command"), Some(&json!("test.row")));
    assert_eq!(button.pointer("/dropDown/rows/1/kind"), Some(&json!("separator")));
}

/// Covers GITREMOTE-003, NOTDONE-002 and NOTDONE-005: a button that opens a menu is implemented exactly while at least one command row of its menu is,
/// also when that row lies in a submenu.
#[test]
fn toolbar_state_when_a_button_opens_a_menu_should_mark_it_by_whether_a_row_works() {
    // Arrange
    let context = TestAppContext::single();
    let placeholder_row = CommandId::new("test.placeholder-row");
    let registered_row = CommandId::new("test.registered-row");
    let unimplemented_row = CommandId::new("test.unimplemented-row");
    context
        .update(|app| {
            CommandDispatcher::register_placeholder(app, Command::new(placeholder_row, "Later"))?;
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(registered_row, "Works"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(unimplemented_row, "Never").not_implemented(), Some(handler))
        })
        .expect("the ids are new");
    let cases: [(&str, Vec<MenuItem>, bool); 4] = [
        ("empty", Vec::new(), false),
        ("only placeholders", vec![MenuItem::Command(placeholder_row), MenuItem::Separator], false),
        ("only an unimplemented command", vec![MenuItem::Command(unimplemented_row)], false),
        ("a working row in a submenu", vec![MenuItem::Separator, MenuItem::Submenu { label: "More", items: vec![MenuItem::Command(registered_row)] }], true),
    ];

    // Act
    let shown: Vec<bool> = cases
        .iter()
        .map(|(_, rows, _)| {
            let items = [ToolbarItem::Button(ToolbarButton::new(CommandId::new("test.menu"), "additional-operations", "More").with_menu(rows.clone()))];
            context.read(|app| toolbar_state(&items, app).pointer("/0/isImplemented") == Some(&json!(true)))
        })
        .collect();

    // Assert
    for ((case, _, expected), is_implemented) in cases.iter().zip(shown) {
        assert_eq!(is_implemented, *expected, "case: {case}");
    }
}

/// Covers GITREMOTE-001: a button that opens a menu runs no command itself and has no drop-down part.
#[test]
fn click_when_a_button_opens_a_menu_should_not_run_its_command_or_show_a_drop_down_part() {
    // Arrange
    let mut context = TestAppContext::single();
    let command = CommandId::new("test.menu");
    let run_count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&run_count);
    context.update(|app| {
        let handler: CommandHandler = Rc::new(move |_, _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(command, "Menu"), Some(handler)).expect("the id is new");
    });
    let button = ToolbarButton::new(command, "additional-operations", "Additional operations").with_menu(vec![MenuItem::Command(CommandId::new("test.row"))]);
    let owner = ButtonOwner { button, press_count: Rc::new(Cell::new(0)) };
    let (_view, window) = context.add_window_view(|_, _| owner);
    let position = window.debug_bounds("test.menu-button").expect("the button is drawn").center();

    // Act
    window.simulate_click(position, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(run_count.get(), 0, "the button itself runs no command");
    assert!(window.debug_bounds("test.menu-drop-down").is_none(), "there is no drop-down part");
    assert!(window.debug_bounds("test.menu-button").is_some(), "the button is drawn");
}

/// Covers TESTEXP-002, NOTDONE-005 and NOTDONE-006: a button with an arrow whose command opens a menu lists the rows under it, and is implemented exactly
/// while one of them is, whatever its own command is.
#[test]
fn toolbar_state_when_a_button_with_an_arrow_opens_a_menu_should_list_the_rows_and_mark_it_by_whether_a_row_works() {
    // Arrange
    let context = TestAppContext::single();
    let menu = CommandId::new("test.open-menu");
    let placeholder_row = CommandId::new("test.placeholder-row");
    let registered_row = CommandId::new("test.registered-row");
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(menu, "Open Menu"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register_placeholder(app, Command::new(placeholder_row, "Later"))?;
            CommandDispatcher::register(app, Command::new(registered_row, "Works"), Some(handler))
        })
        .expect("the ids are new");
    let button = |rows: Vec<MenuItem>| [ToolbarItem::Button(ToolbarButton::new(menu, "gear", "Options").with_drop_down_arrow_menu(rows).drop_down_open(true))];
    let only_later = button(vec![MenuItem::Command(placeholder_row)]);
    let one_works = button(vec![MenuItem::Command(placeholder_row), MenuItem::Separator, MenuItem::Command(registered_row)]);

    // Act
    let (later_state, working_state) = context.read(|app| (toolbar_state(&only_later, app), toolbar_state(&one_works, app)));

    // Assert
    assert_eq!(later_state.pointer("/0/command"), Some(&json!("test.open-menu")));
    assert_eq!(later_state.pointer("/0/isImplemented"), Some(&json!(false)));
    assert_eq!(later_state.pointer("/0/dropDown/command"), Some(&json!("test.open-menu")));
    assert_eq!(later_state.pointer("/0/dropDown/isOpen"), Some(&json!(true)));
    assert_eq!(later_state.pointer("/0/dropDown/rows/0/command"), Some(&json!("test.placeholder-row")));
    assert_eq!(working_state.pointer("/0/isImplemented"), Some(&json!(true)));
    assert_eq!(working_state.pointer("/0/dropDown/rows/2/command"), Some(&json!("test.registered-row")));
}

/// Covers BREAKPOINT-041: a button without an icon has its arrow behind its text, and its state gives the text and the rows.
#[test]
fn without_icon_when_the_button_opens_a_menu_should_draw_its_arrow_behind_its_text() {
    // Arrange
    let mut context = TestAppContext::single();
    let command = CommandId::new("test.open-new");
    context.update(|app| CommandDispatcher::register(app, Command::new(command, "New"), Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");
    let button = ToolbarButton::without_icon(command, "New", "Add something").with_drop_down_arrow_menu(vec![MenuItem::Command(command)]);
    let state = context.read(|app| toolbar_state(&[ToolbarItem::Button(button.clone())], app));
    let owner = ButtonOwner { button, press_count: Rc::new(Cell::new(0)) };

    // Act
    let (_view, window) = context.add_window_view(|_, _| owner);
    let [whole, text, arrow] = ["button", "text", "arrow"].map(|part| match part {
        "button" => window.debug_bounds("test.open-new-button"),
        "text" => window.debug_bounds("test.open-new-text"),
        _ => window.debug_bounds("test.open-new-arrow"),
    });

    // Assert
    let (whole, text, arrow) = (whole.expect("the button is drawn"), text.expect("its text is drawn"), arrow.expect("its arrow is drawn"));
    assert!(text.right() <= arrow.left(), "{text:?} before {arrow:?}");
    assert!(whole.left() <= text.left() && arrow.right() <= whole.right(), "{whole:?}");
    assert_eq!((state.pointer("/0/text"), state.pointer("/0/dropDown/rows/0/command")), (Some(&json!("New")), Some(&json!("test.open-new"))));
}

/// Covers TESTEXP-002: a button with an arrow whose command opens a menu runs that command when it is clicked, and has no drop-down part of its own.
#[test]
fn click_when_a_button_with_an_arrow_opens_a_menu_should_run_its_command() {
    // Arrange
    let mut context = TestAppContext::single();
    let command = CommandId::new("test.open-menu");
    let run_count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&run_count);
    context.update(|app| {
        let handler: CommandHandler = Rc::new(move |_, _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(command, "Open Menu"), Some(handler)).expect("the id is new");
    });
    let button = ToolbarButton::new(command, "gear", "Options").with_drop_down_arrow_menu(vec![MenuItem::Command(CommandId::new("test.row"))]);
    let owner = ButtonOwner { button, press_count: Rc::new(Cell::new(0)) };
    let (_view, window) = context.add_window_view(|_, _| owner);
    let position = window.debug_bounds("test.open-menu-button").expect("the button is drawn").center();

    // Act
    window.simulate_click(position, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(run_count.get(), 1, "the click runs the command that opens the menu");
    assert!(window.debug_bounds("test.open-menu-drop-down").is_none(), "there is no drop-down part");
}
