//! Integration tests for the commands, the focus and the keyboard with floating tool windows that are panels inside the main window (DOCK-070 with DOCK-021,
//! DOCK-031, DOCK-044, DOCK-045 and DOCK-059), and for the command that moves and resizes a panel.

use std::collections::BTreeSet;

use gpui::{Bounds, Pixels, TestAppContext};
use rustide_commands::{CommandArguments, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_TOOL_WINDOW, FLOAT, PLACE_FLOATING_TOOL_WINDOW, POSITION_MENU, SHOW_TOOL_WINDOW, StateRegistry,
    ToolWindowInUse,
};
use serde_json::json;

use crate::{
    docking::{docked_tool_windows, refusal, run_for},
    file_command_shell::{EXPLORER, OUTPUT},
    panel_shell::{PAD, PanelShell},
};

/// Covers DOCK-070: keys go to the panel that has the focus, a click into another one moves it there, and showing one gives it the focus and the front.
#[test]
fn show_tool_window_when_it_is_a_panel_should_give_it_the_keyboard_and_the_front() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    shell.press_keys("a b");
    let typed = shell.heard().keys;
    shell.float(EXPLORER, ("800", "200"));
    shell.press_keys("c");
    let typed_elsewhere = shell.heard().keys;

    // Act
    let shown = shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
    shell.press_keys("d");

    // Assert
    assert_eq!((typed, typed_elsewhere, shell.heard().keys), (2, 2, 3));
    assert_eq!((shown, shell.order()), (CommandOutcome::Completed, vec![EXPLORER, PAD]));
    assert_eq!(shell.shell.context.read(ToolWindowInUse::current), Some(PAD));
    let explorer = shell.panel(EXPLORER).expect("there is a panel").center();
    shell.click(explorer);
    assert!(shell.has_focus(EXPLORER));
    assert_eq!(shell.shell.context.read(ToolWindowInUse::current), Some(EXPLORER));
}

/// Covers DOCK-070 with DOCK-059 and DOCK-044: Esc goes from a panel to the document, and so does the focus when the panel closes. Shift+Esc closes it.
#[test]
fn close_tool_window_when_a_panel_has_the_focus_should_give_it_to_the_document() {
    for keys in ["escape", "shift-escape"] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.shell.open("first.txt");
        shell.float(PAD, ("400", "200"));
        let had_focus = shell.has_focus(PAD);

        // Act
        shell.press_keys(keys);

        // Assert
        let documents = shell.shell.documents.clone();
        let is_in_document = shell.window.update(|window, app| documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)));
        assert!(had_focus && is_in_document, "{keys}: the focus is elsewhere");
        assert_eq!(shell.panel(PAD).is_some(), keys == "escape", "{keys}");
    }
}

/// Covers DOCK-070 with DOCK-021: the window position menu opens at the panel, lies above it and docks it.
#[test]
fn position_menu_when_the_window_is_a_panel_should_open_over_it_and_dock_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let panel = shell.panel(PAD).expect("there is a panel");

    // Act
    let opened = shell.run(POSITION_MENU, PAD, &[]);
    let row = shell.drawn("menu-0-row-1").expect("the menu has the row Dock");
    let presses_before = shell.heard().presses;
    shell.click(row.center());

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    let is_beside = |bounds: Bounds<Pixels>| bounds.top() > panel.top() && bounds.left() > panel.left() && bounds.top() < panel.bottom();
    assert!(is_beside(row), "the menu is at {row:?}, the panel at {panel:?}");
    assert_eq!((shell.is_floating(PAD), shell.heard().presses), (false, presses_before));
}

/// Covers DOCK-070 with BUILD-050: what comes forward by itself goes in front of the other panels, but not of the one that the user works in, and takes no key.
#[test]
fn bring_forward_when_the_user_works_in_a_panel_should_leave_that_one_in_front() {
    for is_user_in_a_panel in [true, false] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        shell.float(EXPLORER, ("420", "220"));
        shell.float(OUTPUT, ("440", "240"));
        if !is_user_in_a_panel {
            shell.shell.open("first.txt");
        }
        let docking = shell.shell.docking.clone();

        // Act
        let brought = shell.shell.context.update(|app| docking.update(app, |service, context| service.bring_forward(PAD, context)));
        shell.shell.context.run_until_parked();

        // Assert
        let expected = if is_user_in_a_panel { vec![EXPLORER, PAD, OUTPUT] } else { vec![EXPLORER, OUTPUT, PAD] };
        assert_eq!((brought, shell.order()), (Ok(()), expected), "in a panel: {is_user_in_a_panel}");
        assert!(!shell.has_focus(PAD), "in a panel: {is_user_in_a_panel}");
    }
}

/// Covers DOCK-070 with DOCK-028: a window joins a panel as a tab, a click on a tab shows it, and what cannot be done with a floating window is refused.
#[test]
fn dock_tool_window_when_the_target_is_a_panel_should_make_a_tab_of_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    shell.float(OUTPUT, ("900", "200"));
    let group = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(PAD).map(|found| found.id.0)).expect("the pad is there");

    // Act
    let docked = shell.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", &format!("group:{group}:center"))]);
    let order = shell.order();
    let shown = shell.drawn(PAD.as_str()).is_some();
    let tab = shell.drawn("tool-window-tab-pad").expect("the pad has a tab").center();
    shell.click(tab);
    let hidden = shell.run(AUTO_HIDE, PAD, &[]);

    // Assert
    assert_eq!((docked, order, shown), (CommandOutcome::Completed, vec![OUTPUT, EXPLORER], false));
    assert!(shell.drawn(PAD.as_str()).is_some() && shell.has_focus(PAD), "the tab does not show the pad");
    assert!(refusal(&hidden).is_some(), "{hidden:?}");
    assert_eq!(shell.run(CLOSE_TOOL_WINDOW, PAD, &[("wholeGroup", "true")]), CommandOutcome::Completed);
    assert_eq!((shell.panel(PAD), shell.run(DOCK, OUTPUT, &[]), shell.panel(OUTPUT)), (None, CommandOutcome::Completed, None));
}

/// Covers DOCK-070: the command moves and resizes a panel. What is left out stays as it is, a size that is too small becomes the least one, and an agent needs
/// no permission for it.
#[test]
fn place_floating_tool_window_when_the_window_is_a_panel_should_change_what_is_given() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let mut places = Vec::new();

    for arguments in [&[("x", "500")][..], &[("y", "300"), ("width", "320")], &[("height", "240")], &[], &[("width", "1"), ("height", "1")]] {
        let named = CommandArguments::default().with("toolWindow", PAD.as_str());
        let all = arguments.iter().fold(named, |given, (name, value)| given.with(*name, *value));

        // Act
        let outcome = shell.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
                CommandDispatcher::run(PLACE_FLOATING_TOOL_WINDOW, &all, agent_app)
            })
        });
        shell.shell.context.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{arguments:?}");
        places.push(shell.place(PAD));
    }
    assert_eq!(places[0], Some([500.0, 200.0, 300.0, 200.0]));
    assert_eq!(places[1], Some([500.0, 300.0, 320.0, 200.0]));
    assert_eq!((places[2], places[3]), (Some([500.0, 300.0, 320.0, 240.0]), Some([500.0, 300.0, 320.0, 240.0])));
    assert!(places[4].is_some_and(|[_, _, width, height]| width > 50.0 && height > 20.0), "{:?}", places[4]);
}

/// Covers DOCK-070: what cannot be is refused with a reason, and nothing changes.
#[test]
fn place_floating_tool_window_when_it_cannot_be_should_say_why() {
    // Arrange
    let shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let before = shell.state("/layout");
    let cases = [
        (PLACE_FLOATING_TOOL_WINDOW, EXPLORER, ("x", "10"), "does not float"),
        (PLACE_FLOATING_TOOL_WINDOW, PAD, ("x", "far"), "x must be a number"),
        (PLACE_FLOATING_TOOL_WINDOW, PAD, ("y", "NaN"), "y must be a number"),
        (PLACE_FLOATING_TOOL_WINDOW, PAD, ("width", "0"), "more than 0"),
        (PLACE_FLOATING_TOOL_WINDOW, PAD, ("height", "-5"), "more than 0"),
        (FLOAT, EXPLORER, ("monitor", "any"), "inside the main window"),
    ];

    for (command, id, argument, reason) in cases {
        // Act
        let outcome = shell.run(command, id, &[argument]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|told| told.contains(reason)), "{argument:?}: {:?}", refusal(&outcome));
        assert_eq!(shell.state("/layout"), before, "{argument:?}");
    }
}

/// Covers DOCK-070: where floating windows are windows of the desktop, the command refuses and says so, and the state tells the two apart.
#[test]
fn place_floating_tool_window_when_floating_windows_are_windows_of_the_desktop_should_refuse() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    run_for(&context, FLOAT, EXPLORER);
    let before = context.read(|app| docking.read(app).layout().clone());

    // Act
    let outcome = run_for(&context, PLACE_FLOATING_TOOL_WINDOW, EXPLORER);

    // Assert
    assert!(refusal(&outcome).is_some_and(|told| told.contains("window of the desktop")), "{:?}", refusal(&outcome));
    assert_eq!(context.read(|app| docking.read(app).layout().clone()), before);
    let state = context.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
    let shell = PanelShell::new().expect("the main window can be opened");
    assert_eq!((state.get("floatingIn"), shell.state("/floatingIn")), (Some(&json!("own-windows")), json!("main-window")));
}
