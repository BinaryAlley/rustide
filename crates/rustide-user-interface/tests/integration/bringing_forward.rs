//! Integration tests for [`DockingService::bring_forward`]: how something that goes on in the background, such as a build, shows a tool window without
//! disturbing the user (BUILDBASE-004).

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, TestAppContext};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, DOCK_TOOL_WINDOW, DockingError, DockingEvent, DockingService, FLOAT, SHOW_TOOL_WINDOW, ToolWindowId,
};
use serde_json::json;

use crate::{
    docking::{EXPLORER, OUTPUT, docked_tool_windows, run_for},
    file_command_shell::{self, FileCommandShell},
};

/// Brings `id` forward, as a feature does.
fn bring_forward(context: &TestAppContext, docking: &Entity<DockingService>, id: ToolWindowId) -> Result<(), DockingError> {
    let result = context.update(|app| docking.update(app, |service, service_context| service.bring_forward(id, service_context)));
    context.run_until_parked();
    result
}

/// Puts the output of a docking service out of sight.
type HideOutput = fn(&TestAppContext, &Entity<DockingService>);

/// Returns whether the output is in front of the other tabs of its group, the number of that group, and whether it floats.
fn output_place(context: &TestAppContext, docking: &Entity<DockingService>) -> (bool, Option<u32>, bool) {
    context.read(|app| {
        let layout = docking.read(app).layout();
        let group = layout.group_of(OUTPUT);
        (group.and_then(|found| layout.shown_window(found)) == Some(OUTPUT), group.map(|found| found.id.0), layout.is_floating(OUTPUT))
    })
}

/// Covers BUILD-052 and BUILDBASE-004: the window opens in the group where it last was, the user goes on working in the explorer, and
/// nothing asks for the focus.
#[test]
fn bring_forward_when_the_window_is_out_of_sight_should_show_it_where_it_was_and_leave_the_user_alone() {
    let closed: HideOutput = |context, _| drop(run_for(context, CLOSE_TOOL_WINDOW, OUTPUT));
    let closed_while_floating: HideOutput = |context, _| {
        for command in [FLOAT, CLOSE_TOOL_WINDOW] {
            run_for(context, command, OUTPUT);
        }
    };
    let closed_with_the_user_in_a_floating_window: HideOutput = |context, _| {
        run_for(context, CLOSE_TOOL_WINDOW, OUTPUT);
        run_for(context, FLOAT, EXPLORER);
    };
    let cases = [
        ("closed", closed),
        ("closed while floating", closed_while_floating),
        ("closed, with the user in a floating window", closed_with_the_user_in_a_floating_window),
    ];
    for (name, hide) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = docked_tool_windows(&context).expect("the commands are new");
        hide(&context, &docking);
        run_for(&context, SHOW_TOOL_WINDOW, EXPLORER);
        let (was_in_front, group, is_floating) = output_place(&context, &docking);
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let _subscription = context.update(|app| app.subscribe(&docking, move |_, event: &DockingEvent, _| recorded.borrow_mut().push(*event)));

        // Act
        let result = bring_forward(&context, &docking, OUTPUT);

        // Assert
        assert_eq!((result, was_in_front), (Ok(()), false), "{name}");
        assert_eq!(output_place(&context, &docking), (true, group, is_floating), "{name}");
        assert_eq!(context.read(|app| docking.read(app).active()), Some(EXPLORER), "{name}");
        assert_eq!(events.borrow().as_slice(), [], "{name}");
    }
}

/// Covers BUILD-050 and BUILD-051: a window hidden to an edge neither slides out nor slides in, and one that is slid out elsewhere stays out.
#[test]
fn bring_forward_when_a_window_is_auto_hidden_should_not_slide_anything() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    for id in [EXPLORER, OUTPUT] {
        run_for(&context, AUTO_HIDE, id);
    }
    let state = || context.read(|app| (docking.read(app).slid_out(), docking.read(app).layout().is_auto_hidden(OUTPUT)));
    let mut states = Vec::new();

    // Act
    let hidden = bring_forward(&context, &docking, OUTPUT);
    states.push(state());
    for slid_out in [OUTPUT, EXPLORER] {
        run_for(&context, SHOW_TOOL_WINDOW, slid_out);
        bring_forward(&context, &docking, OUTPUT).expect("the window is registered");
        states.push(state());
    }

    // Assert
    assert_eq!(hidden, Ok(()));
    assert_eq!(states, [(None, true), (Some(OUTPUT), true), (Some(EXPLORER), true)]);
}

/// Covers BUILD-052: a window that was closed while its group is hidden to an edge gets its tab there back, and stays hidden.
#[test]
fn bring_forward_when_a_window_was_closed_in_an_auto_hidden_group_should_bring_back_its_tab_only() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    run_for(&context, AUTO_HIDE, OUTPUT);
    run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);
    run_for(&context, SHOW_TOOL_WINDOW, EXPLORER);
    let state = || {
        context.read(|app| {
            let service = docking.read(app);
            let has_tab = service.layout().auto_hidden().values().flatten().any(|id| *id == OUTPUT);
            (has_tab, service.slid_out(), service.active())
        })
    };
    let before = state();

    // Act
    let result = bring_forward(&context, &docking, OUTPUT);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!((before, state()), ((false, None, Some(EXPLORER)), (true, None, Some(EXPLORER))));
}

/// Covers BUILD-052 in the main window, with both tool windows in one group: the focus goes on to the window shown when the one it covers was in use, and stays
/// in the document when the user works there.
#[test]
fn bring_forward_when_it_covers_another_window_should_move_the_focus_only_from_that_window() {
    for is_in_use in [true, false] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let group = shell.context.read(|app| shell.docking.read(app).layout().group_of(file_command_shell::EXPLORER).map_or(0, |found| found.id.0));
        let target = format!("group:{group}:center");
        shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", file_command_shell::OUTPUT.as_str()), ("target", &target)]);
        shell.show(file_command_shell::EXPLORER);
        if !is_in_use {
            shell.open("notes.txt");
        }
        window.run_until_parked();
        let focus_before = window.update(|drawn, app| drawn.focused(app));
        let was_covered = window.debug_bounds("output").is_none();

        // Act
        bring_forward(&shell.context, &shell.docking, file_command_shell::OUTPUT).expect("the window is registered");
        window.run_until_parked();

        // Assert
        let case = format!("the covered window is in use: {is_in_use}");
        let focus = window.update(|drawn, app| drawn.focused(app));
        let output_focus = shell.context.read(|app| {
            let registered = shell.docking.read(app).tool_window(file_command_shell::OUTPUT);
            registered.map(|found| found.entry.focus_handle().clone())
        });
        assert!(was_covered && window.debug_bounds("output").is_some(), "{case}: the window did not come to the front");
        assert!(focus_before.is_some(), "{case}: nothing had the focus");
        assert_eq!(focus == output_focus, is_in_use, "{case}");
        assert_eq!(focus == focus_before, !is_in_use, "{case}");
    }
}

/// Covers AGENTS.md rule 60: the feature that brings a window may not be there, and whoever wants to show it is told so and changes nothing.
#[test]
fn bring_forward_when_no_such_window_is_registered_should_return_an_error_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let before = context.read(|app| docking.read(app).to_json());

    // Act
    let result = bring_forward(&context, &docking, ToolWindowId::new("missing"));

    // Assert
    assert_eq!(result, Err(DockingError::UnknownToolWindow { id: "missing".to_owned() }));
    assert_eq!(context.read(|app| docking.read(app).to_json()), before);
}

/// Covers BUILDBASE-004 and NAVHIST-024 in the main window: the keyboard focus stays where it is, and since the user did not go anywhere, the navigation
/// history records nothing.
#[test]
fn bring_forward_when_the_main_window_is_open_should_leave_the_focus_and_the_navigation_history() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let closed = shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", file_command_shell::OUTPUT.as_str())]);
    shell.show(file_command_shell::EXPLORER);
    let explorer = shell.explorer_focus();
    let history = shell.state("shell.navigation-history");
    let had_focus = window.update(|drawn, _| explorer.is_focused(drawn));

    // Act
    bring_forward(&shell.context, &shell.docking, file_command_shell::OUTPUT).expect("the window is registered");
    window.run_until_parked();

    // Assert
    assert_eq!((closed, had_focus), (CommandOutcome::Completed, true));
    assert!(window.debug_bounds("output").is_some(), "the window is not drawn");
    assert!(window.update(|drawn, _| explorer.is_focused(drawn)), "the explorer lost the focus");
    assert_eq!(shell.state("shell.navigation-history"), history);
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("explorer")));
}
