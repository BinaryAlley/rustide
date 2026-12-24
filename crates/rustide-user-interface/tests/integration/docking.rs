//! Integration tests for the docking commands, run as automation runs them, and for the dock area drawn in a
//! headless window.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, Render, TestAppContext, Window, div, point,
    px,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, ActiveTheme, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_TOOL_WINDOW, DockArea, DockNode, DockSide, DockTarget, DockingEvent,
    DockingService, DocumentWell, FLOAT, GroupPosition, POSITION_MENU, RESET_WINDOW_LAYOUT, RESIZE_PANE, SHOW_TOOL_WINDOW, SLIDE_IN, StateRegistry,
    StatusMessage, ToolWindowEntry, ToolWindowId, register_docking_commands, register_tool_window, tool_window,
};

/// The first test tool window, docked on the right.
pub(crate) const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// The second test tool window, docked at the bottom.
pub(crate) const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// A tool window with nothing in it.
pub(crate) struct BlankToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl BlankToolWindow {
    /// Creates the content of a tool window.
    pub(crate) fn new(context: &Context<'_, Self>) -> Self {
        Self { focus_handle: context.focus_handle() }
    }
}

impl Focusable for BlankToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

/// Creates a docking service with the docking commands and two tool windows: the explorer on the right and the
/// output at the bottom, each with a show command.
pub(crate) fn docked_tool_windows(context: &TestAppContext) -> Result<Entity<DockingService>, rustide_commands::CommandError> {
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let docking = app.new(|_| DockingService::new(0.25));
        register_docking_commands(app, &docking)?;
        for (id, title, side, show) in [(EXPLORER, "Explorer", DockSide::Right, "test.show-explorer"), (OUTPUT, "Output", DockSide::Bottom, "test.show-output")]
        {
            let view = app.new(|view_context| BlankToolWindow::new(view_context));
            let entry = ToolWindowEntry::new(title, &view, app);
            register_tool_window(app, &docking, id, tool_window(entry, side), Command::new(CommandId::new(show), title))?;
        }
        Ok(docking)
    })
}

/// Returns the path from the root to the group holding `id`, which says where the window is docked.
fn docked_path(docking: &Entity<DockingService>, id: ToolWindowId, app: &App) -> Option<Vec<usize>> {
    docking.read(app).layout().root().find_path(&|node| matches!(node, DockNode::Group(group) if group.windows.contains(&id)))
}

/// Returns why the command of `outcome` did nothing, or `None` for an outcome that gives no reason. The form for debugging leaves the reason of a failure
/// out, so a test that looks for words asks this.
pub(crate) fn refusal(outcome: &CommandOutcome) -> Option<&str> {
    match outcome {
        CommandOutcome::Failed { message } => Some(message),
        CommandOutcome::Completed
        | CommandOutcome::Asked { .. }
        | CommandOutcome::Started { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => None,
    }
}

/// Runs `command` for the tool window `id`.
pub(crate) fn run_for(context: &TestAppContext, command: CommandId, id: ToolWindowId) -> CommandOutcome {
    context.update(|app| CommandDispatcher::run(command, &CommandArguments::default().with("toolWindow", id.as_str()), app))
}

#[test]
fn register_tool_window_when_registered_should_dock_it_open_along_its_default_side() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let docking = docked_tool_windows(&context).expect("the commands are new");

    // Assert
    context.read(|app| {
        let service = docking.read(app);
        assert!(service.layout().is_open(EXPLORER) && service.layout().is_open(OUTPUT));
        assert!(!service.layout().is_floating(EXPLORER));
        assert_eq!(service.tool_window_ids().len(), 2);
    });
}

#[test]
fn close_when_run_should_close_the_window_and_its_show_command_should_reopen_it_where_it_was() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let group_before = context.read(|app| docking.read(app).layout().group_of(EXPLORER).map(|group| group.id));

    // Act
    let closed = run_for(&context, CLOSE_TOOL_WINDOW, EXPLORER);
    let is_open_after_close = context.read(|app| docking.read(app).layout().is_open(EXPLORER));
    let reopened = context.update(|app| CommandDispatcher::run(CommandId::new("test.show-explorer"), &CommandArguments::default(), app));

    // Assert
    assert_eq!(closed, CommandOutcome::Completed);
    assert!(!is_open_after_close, "DOCK-025: Close hides the window");
    assert_eq!(reopened, CommandOutcome::Completed);
    context.read(|app| {
        let service = docking.read(app);
        assert!(service.layout().is_open(EXPLORER), "MENUBAR-027: the show command opens it again");
        assert_eq!(service.layout().group_of(EXPLORER).map(|group| group.id), group_before, "it comes back where it was");
        assert_eq!(service.active(), Some(EXPLORER), "MENUBAR-026: the shown window is active");
    });
}

#[test]
fn auto_hide_when_run_should_hide_the_window_to_its_edge_and_showing_it_should_slide_it_out() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");

    // Act
    let hidden = run_for(&context, AUTO_HIDE, EXPLORER);
    let strips = context.read(|app| docking.read(app).layout().auto_hidden());
    let shown = run_for(&context, SHOW_TOOL_WINDOW, EXPLORER);
    let slid_out = context.read(|app| docking.read(app).slid_out());
    let slid_in = context.update(|app| CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), app));
    let after_slide_in = context.read(|app| docking.read(app).slid_out());
    let pinned = run_for(&context, AUTO_HIDE, EXPLORER);

    // Assert
    assert_eq!((hidden, shown, slid_in, pinned), (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(strips.get(&DockSide::Right), Some(&vec![EXPLORER]), "DOCK-032: the window hides to the right strip");
    assert_eq!(slid_out, Some(EXPLORER), "DOCK-033: showing it slides it out");
    assert_eq!(after_slide_in, None);
    context.read(|app| assert!(!docking.read(app).layout().is_auto_hidden(EXPLORER), "DOCK-034: the pin docks it again"));
}

#[test]
fn float_and_dock_when_run_should_move_the_window_out_and_back_into_its_group() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let path_before = context.read(|app| docked_path(&docking, EXPLORER, app));

    // Act
    let floated = run_for(&context, FLOAT, EXPLORER);
    let is_floating = context.read(|app| docking.read(app).layout().is_floating(EXPLORER));
    let docked = run_for(&context, DOCK, EXPLORER);

    // Assert
    assert_eq!((floated, docked), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(is_floating, "DOCK-023: Float takes the window out of the main window");
    context.read(|app| {
        let layout = docking.read(app).layout();
        assert!(!layout.is_floating(EXPLORER));
        assert_eq!(docked_path(&docking, EXPLORER, app), path_before, "DOCK-023: Dock puts it back where it was");
        assert_eq!(layout.floating().len(), 0);
    });
}

#[test]
fn dock_tool_window_when_the_target_is_an_edge_should_dock_the_window_along_that_edge() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let arguments = CommandArguments::default().with("toolWindow", "explorer").with("target", "edge:left");

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    context.read(|app| {
        let layout = docking.read(app).layout();
        let first_group = match layout.root() {
            DockNode::Split(split) => split.children.first().and_then(|child| match &child.node {
                DockNode::Group(group) => Some(group.windows.clone()),
                DockNode::DocumentWell | DockNode::Split(_) => None,
            }),
            DockNode::DocumentWell | DockNode::Group(_) => None,
        };
        assert_eq!(first_group, Some(vec![EXPLORER]), "DOCK-026: the window is now first along the row, on the left");
    });
}

#[test]
fn run_when_the_arguments_are_wrong_should_fail_and_leave_the_layout_alone() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let before = context.read(|app| docking.read(app).to_json());
    let cases = [
        (DOCK_TOOL_WINDOW, CommandArguments::default().with("toolWindow", "explorer").with("target", "nowhere")),
        (DOCK_TOOL_WINDOW, CommandArguments::default().with("toolWindow", "no-such-window").with("target", "edge:left")),
        (CLOSE_TOOL_WINDOW, CommandArguments::default()),
        (RESIZE_PANE, CommandArguments::default().with("split", "").with("index", "0").with("share", "wide")),
        (RESIZE_PANE, CommandArguments::default().with("split", "x/1").with("index", "0").with("share", "0.5")),
        (RESIZE_PANE, CommandArguments::default().with("split", "").with("index", "-1").with("share", "0.5")),
        (RESIZE_PANE, CommandArguments::default().with("split", "").with("index", "40").with("share", "0.5")),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = context.update(|app| CommandDispatcher::run(command, &arguments, app));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} with {:?} gave {outcome:?}", arguments.names().collect::<Vec<_>>());
    }
    assert_eq!(context.read(|app| docking.read(app).to_json()), before);
}

#[test]
fn resize_pane_when_run_should_change_the_share_of_the_pane() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let weights = |app: &App| match docking.read(app).layout().root() {
        DockNode::Split(split) => split.children.iter().map(|child| child.weight).collect::<Vec<_>>(),
        DockNode::DocumentWell | DockNode::Group(_) => Vec::new(),
    };
    let before = context.read(weights);
    let arguments = CommandArguments::default().with("split", "").with("index", "0").with("share", "0.5");

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(RESIZE_PANE, &arguments, app));
    let after = context.read(weights);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_ne!(before, after);
    assert!(after.first().zip(after.get(1)).is_some_and(|(first, second)| (first - second).abs() < 0.001), "after: {after:?}");
}

#[test]
fn reset_window_layout_when_run_should_open_every_window_at_its_default_place() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let first_layout = context.read(|app| docking.read(app).layout().to_json());
    let _closed = run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);
    let _floated = run_for(&context, FLOAT, EXPLORER);

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(RESET_WINDOW_LAYOUT, &CommandArguments::default(), app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(context.read(|app| docking.read(app).layout().to_json()), first_layout, "DOCK-036");
}

#[test]
fn position_menu_when_run_should_ask_for_the_menu_of_that_window() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (signal, requests) = async_channel::unbounded::<ToolWindowId>();
    let _subscription = context.update(|app| {
        app.subscribe(&docking, move |_, event: &DockingEvent, _| {
            if let DockingEvent::PositionMenuRequested(id) = *event {
                let sent = signal.try_send(id);
                assert_eq!(sent, Ok(()));
            }
        })
    });

    // Act
    let outcome = run_for(&context, POSITION_MENU, OUTPUT);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(requests.try_recv(), Ok(OUTPUT), "DOCK-020");
}

#[test]
fn read_when_a_window_is_closed_should_show_the_docking_state() {
    // Arrange
    let context = TestAppContext::single();
    let _docking = docked_tool_windows(&context).expect("the commands are new");
    let _closed = run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);

    // Act
    let state = context.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();

    // Assert
    let windows = state["toolWindows"].as_array().map(Vec::len);
    assert_eq!(windows, Some(2));
    assert_eq!(state["toolWindows"][1]["id"], "output");
    assert_eq!(state["toolWindows"][1]["isOpen"], false);
    assert_eq!(state["toolWindows"][0]["isOpen"], true);
}

#[test]
fn render_when_a_title_bar_is_dragged_to_the_left_edge_target_should_dock_the_window_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (_area, window) =
        context.add_window_view(|window, window_context| DockArea::new(docking.clone(), window_context.new(|_| DocumentWell::new()), window, window_context));
    window.run_until_parked();
    let size = window.update(|window, _| window.viewport_size());
    let width = f32::from(size.width);
    let height = f32::from(size.height);
    let metrics = Theme::dark().metrics;
    let title = point(px(width * 0.9), px(metrics.accent_line_height.get() + 6.0));
    let margin = metrics.frame_margin.get();
    let left_target = point(px(margin + metrics.edge_target_inset.get() + 10.0), px((height - margin) / 2.0));

    // Act
    window.simulate_mouse_down(title, gpui::MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(point(px(width * 0.5), px(height * 0.3)), Some(gpui::MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(left_target, Some(gpui::MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_up(left_target, gpui::MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    context.read(|app| {
        let layout = docking.read(app).layout();
        let first_windows = match layout.root() {
            DockNode::Split(split) => split.children.first().and_then(|child| match &child.node {
                DockNode::Group(group) => Some(group.windows.clone()),
                DockNode::DocumentWell | DockNode::Split(_) => None,
            }),
            DockNode::DocumentWell | DockNode::Group(_) => None,
        };
        assert_eq!(first_windows, Some(vec![EXPLORER]), "DOCK-026: dropped on the left edge target");
    });
}

#[test]
fn is_shown_when_the_window_is_moved_about_should_say_whether_its_content_can_be_seen() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let is_shown = |id: ToolWindowId| context.read(|app| docking.read(app).is_shown(id));
    let at_first = (is_shown(EXPLORER), is_shown(OUTPUT));
    let group = context.read(|app| docking.read(app).layout().group_of(EXPLORER).map(|group| group.id)).expect("it is docked");

    // Act
    let target = DockTarget::Group { group, position: GroupPosition::Center };
    context.update(|app| docking.update(app, |service, service_context| service.dock(OUTPUT, target, service_context))).expect("the group is there");
    let in_one_group = (is_shown(EXPLORER), is_shown(OUTPUT));
    drop(run_for(&context, AUTO_HIDE, OUTPUT));
    let hidden = (is_shown(EXPLORER), is_shown(OUTPUT));
    drop(run_for(&context, SHOW_TOOL_WINDOW, EXPLORER));
    let slid_out = (is_shown(EXPLORER), is_shown(OUTPUT));
    drop(run_for(&context, CLOSE_TOOL_WINDOW, EXPLORER));

    // Assert
    assert_eq!((at_first, in_one_group), ((true, true), (false, true)));
    assert_eq!((hidden, slid_out), ((false, false), (true, false)));
    assert!(!is_shown(EXPLORER) && !is_shown(ToolWindowId::new("unknown")));
}

/// Covers FINDFILES-073: a feature is told that its window was closed, and not when the layout is reset, which closes windows too.
#[test]
fn close_when_run_should_say_which_window_was_closed_unlike_a_reset() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (signal, closed) = async_channel::unbounded::<ToolWindowId>();
    let _subscription = context.update(|app| {
        app.subscribe(&docking, move |_, event: &DockingEvent, _| {
            if let DockingEvent::Closed(id) = *event {
                let sent = signal.try_send(id);
                assert_eq!(sent, Ok(()));
            }
        })
    });

    // Act
    let outcome = run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);
    let _reset = context.update(|app| CommandDispatcher::run(RESET_WINDOW_LAYOUT, &CommandArguments::default(), app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((closed.try_recv(), closed.try_recv().is_err()), (Ok(OUTPUT), true));
}
