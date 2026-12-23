//! Integration tests for [`DockingService::bring_forward`]: how something that goes on in the background, such as a build, shows a tool window without
//! disturbing the user (BUILDBASE-004).

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, Modifiers, TestAppContext, point, px};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK_TOOL_WINDOW, DockingError, DockingEvent, DockingService, FLOAT, SHOW_TOOL_WINDOW, ToolWindowId,
};
use serde_json::{Value, json};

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

/// Covers BUILD-050, BUILD-051 and BUILD-052: a window hidden to an edge slides out and stays auto-hidden, in place of another one that is out. Nothing asks
/// for the focus, unless the user worked in the one whose place it takes.
#[test]
fn bring_forward_when_a_window_is_auto_hidden_should_slide_it_out_and_keep_it_auto_hidden() {
    for (out_before, moves_focus) in [(None, false), (Some(OUTPUT), false), (Some(EXPLORER), true)] {
        // Arrange
        let context = TestAppContext::single();
        let docking = docked_tool_windows(&context).expect("the commands are new");
        for id in [EXPLORER, OUTPUT] {
            run_for(&context, AUTO_HIDE, id);
        }
        if let Some(id) = out_before {
            run_for(&context, SHOW_TOOL_WINDOW, id);
        }
        let state = || {
            context.read(|app| {
                let service = docking.read(app);
                (service.slid_out(), service.active(), service.layout().to_json())
            })
        };
        let (was_out, active_before, layout_before) = state();
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let _subscription = context.update(|app| app.subscribe(&docking, move |_, event: &DockingEvent, _| recorded.borrow_mut().push(*event)));

        // Act
        let result = bring_forward(&context, &docking, OUTPUT);

        // Assert
        let case = format!("out before: {out_before:?}");
        let (active, requests) = if moves_focus { (Some(OUTPUT), vec![DockingEvent::FocusRequested(OUTPUT)]) } else { (active_before, Vec::new()) };
        assert_eq!((result, was_out), (Ok(()), out_before), "{case}");
        assert_eq!(state(), (Some(OUTPUT), active, layout_before), "{case}");
        assert_eq!(*events.borrow(), requests, "{case}");
    }
}

/// Covers BUILD-051: a window that is out slides in when one is brought forward that is docked at the same edge, which it would cover, and the focus goes on
/// from it if the user worked there. It stays out when the other one is at another edge or floats.
#[test]
fn bring_forward_when_a_window_is_docked_should_slide_in_the_one_that_is_out_over_its_edge() {
    let cases = [
        ("in use at the same edge", "edge:bottom", false, true, (None, OUTPUT)),
        ("out at the same edge without the focus", "edge:bottom", false, false, (None, OUTPUT)),
        ("in use at another edge", "edge:right", false, true, (Some(EXPLORER), EXPLORER)),
        ("in use at the edge, with the other one floating", "edge:right", true, true, (Some(EXPLORER), EXPLORER)),
    ];
    for (case, target, floats, is_in_use, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = docked_tool_windows(&context).expect("the commands are new");
        let arguments = CommandArguments::default().with("toolWindow", EXPLORER.as_str()).with("target", target);
        let moved = context.update(|app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
        run_for(&context, AUTO_HIDE, EXPLORER);
        run_for(&context, SHOW_TOOL_WINDOW, if is_in_use { EXPLORER } else { OUTPUT });
        if floats {
            run_for(&context, FLOAT, OUTPUT);
            run_for(&context, SHOW_TOOL_WINDOW, EXPLORER);
        }
        bring_forward(&context, &docking, EXPLORER).expect("the window is registered");
        let state = || context.read(|app| (docking.read(app).slid_out(), docking.read(app).active()));
        let before = state();
        let layout = || context.read(|app| docking.read(app).layout().to_json());
        let layout_before = layout();
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let _subscription = context.update(|app| app.subscribe(&docking, move |_, event: &DockingEvent, _| recorded.borrow_mut().push(*event)));

        // Act
        let result = bring_forward(&context, &docking, OUTPUT);

        // Assert
        let (out, active) = expected;
        let user_was_in = if is_in_use { EXPLORER } else { OUTPUT };
        let requests = if active == user_was_in { Vec::new() } else { vec![DockingEvent::FocusRequested(active)] };
        assert_eq!((moved, result), (CommandOutcome::Completed, Ok(())), "{case}");
        assert_eq!(before, (Some(EXPLORER), Some(user_was_in)), "{case}: before");
        assert_eq!((state(), layout()), ((out, Some(active)), layout_before), "{case}");
        assert_eq!(*events.borrow(), requests, "{case}");
    }
}

/// Covers BUILD-052: a window that was closed while its group is hidden to an edge gets its tab there back and slides out, while the user goes on working in
/// the explorer.
#[test]
fn bring_forward_when_a_window_was_closed_in_an_auto_hidden_group_should_bring_back_its_tab_and_slide_it_out() {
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
    assert_eq!((before, state()), ((false, None, Some(EXPLORER)), (true, Some(OUTPUT), Some(EXPLORER))));
}

/// Covers BUILD-050, BUILD-051 and BUILDBASE-004 in the main window: the user types on in the document while a hidden window is out, another hidden one takes
/// its place without the focus too, and only a press of the mouse outside slides it in. Agents read the same in the state.
#[test]
fn bring_forward_when_the_user_types_in_a_document_should_leave_the_window_out_until_the_mouse_is_pressed_outside_it() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    for id in [file_command_shell::EXPLORER, file_command_shell::OUTPUT] {
        shell.run(AUTO_HIDE.as_str(), &[("toolWindow", id.as_str())]);
    }
    shell.open("typed.txt");
    window.run_until_parked();
    let hidden_and_out = || {
        let state = shell.state("shell.docking");
        ["/layout/autoHidden", "/slidOut"].map(|pointer| state.pointer(pointer).cloned().unwrap_or_default())
    };
    let [hidden, out_before] = hidden_and_out();
    let focus_before = window.update(|drawn, app| drawn.focused(app));
    let document = window.debug_bounds("fake-document").expect("the document is drawn");

    for (id, selector, other) in [(file_command_shell::OUTPUT, "output", "explorer"), (file_command_shell::EXPLORER, "explorer", "output")] {
        // Act
        bring_forward(&shell.context, &shell.docking, id).expect("the window is registered");
        window.run_until_parked();
        window.simulate_keystrokes("a b enter");
        shell.settle();

        // Assert
        assert_eq!(hidden_and_out(), [hidden.clone(), json!(selector)], "{selector}");
        assert_eq!((window.debug_bounds(selector).is_some(), window.debug_bounds(other).is_some()), (true, false), "{selector}: which one is drawn");
        assert_eq!(window.update(|drawn, app| drawn.focused(app)), focus_before, "{selector}");
    }

    // Act
    window.simulate_click(document.origin + point(px(5.0), px(5.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(focus_before.is_some() && out_before.is_null(), "nothing had the focus, or a window was out: {out_before}");
    assert_eq!(hidden_and_out(), [hidden, Value::Null], "after the press");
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

/// Covers TESTEXP-032 of specs/test/test-explorer.md: something that an agent started brings a window forward as [`DockingService::bring_forward`] does, but
/// not when the window that the user works in would go out of sight for it, as a tab of the same group or slid out at the same edge.
#[test]
fn bring_forward_beside_user_when_the_window_in_use_would_go_out_of_sight_should_change_nothing() {
    let cases = [
        ("a tab of the same group in use", true, false, EXPLORER, false),
        ("slid out and in use", false, true, EXPLORER, false),
        ("closed, with the user at another edge", false, false, EXPLORER, true),
    ];
    for (case, is_one_group, is_hidden, user_in, is_brought_forward) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = docked_tool_windows(&context).expect("the commands are new");
        if is_one_group {
            let group = context.read(|app| docking.read(app).layout().group_of(EXPLORER).map_or(0, |found| found.id.0));
            let arguments = CommandArguments::default().with("toolWindow", OUTPUT.as_str()).with("target", format!("group:{group}:center"));
            context.update(|app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
        } else if is_hidden {
            for id in [EXPLORER, OUTPUT] {
                run_for(&context, AUTO_HIDE, id);
            }
        } else {
            run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);
        }
        run_for(&context, SHOW_TOOL_WINDOW, user_in);
        let state = || context.read(|app| docking.read(app).to_json());
        let before = state();
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let _subscription = context.update(|app| app.subscribe(&docking, move |_, event: &DockingEvent, _| recorded.borrow_mut().push(*event)));

        // Act
        let result = context.update(|app| docking.update(app, |service, service_context| service.bring_forward_beside_user(OUTPUT, service_context)));
        context.run_until_parked();

        // Assert
        let (is_shown, is_user_window_shown) = context.read(|app| (docking.read(app).is_shown(OUTPUT), docking.read(app).is_shown(user_in)));
        assert_eq!(result, Ok(()), "{case}");
        assert_eq!((is_shown, is_user_window_shown), (is_brought_forward, true), "{case}");
        assert_eq!(state() == before, !is_brought_forward, "{case}");
        assert_eq!(context.read(|app| docking.read(app).active()), Some(user_in), "{case}");
        assert_eq!(events.borrow().as_slice(), [], "{case}");
    }
}

/// Covers TESTEXP-032 in the main window: what the user waited for comes to the front with the focus, and nothing is recorded as a place that they went to.
/// While they work in another program the window comes to the front, and the focus stays where it was.
#[test]
fn show_to_waiting_user_when_the_main_window_is_active_or_not_should_move_the_focus_only_when_it_is() {
    for is_active in [true, false] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", file_command_shell::OUTPUT.as_str())]);
        shell.show(file_command_shell::EXPLORER);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        if !is_active {
            window.deactivate_window();
            window.run_until_parked();
        }
        let history = shell.state("shell.navigation-history");

        // Act
        let result = shell
            .context
            .update(|app| shell.docking.update(app, |service, service_context| service.show_to_waiting_user(file_command_shell::OUTPUT, service_context)));
        window.run_until_parked();

        // Assert
        let case = format!("the main window is active: {is_active}");
        let in_use = if is_active { "output" } else { "explorer" };
        assert_eq!(result, Ok(()), "{case}");
        assert!(window.debug_bounds("output").is_some(), "{case}: the window is not drawn");
        assert_eq!(shell.state("shell.docking").get("active"), Some(&json!(in_use)), "{case}");
        assert_eq!(shell.state("shell.navigation-history"), history, "{case}");
    }
}

/// Covers TESTEXP-032: the feature that brings the window may not be there, as for [`DockingService::bring_forward`].
#[test]
fn show_to_waiting_user_and_bring_forward_beside_user_when_no_such_window_is_registered_should_return_an_error() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let before = context.read(|app| docking.read(app).to_json());
    let missing = ToolWindowId::new("missing");

    // Act
    let (shown, brought) = context.update(|app| {
        docking.update(app, |service, service_context| {
            (service.show_to_waiting_user(missing, service_context), service.bring_forward_beside_user(missing, service_context))
        })
    });

    // Assert
    let expected = Err(DockingError::UnknownToolWindow { id: "missing".to_owned() });
    assert_eq!((shown, brought), (expected.clone(), expected));
    assert_eq!(context.read(|app| docking.read(app).to_json()), before);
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
