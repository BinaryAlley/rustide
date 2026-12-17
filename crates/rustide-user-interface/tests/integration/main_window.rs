//! Integration tests for [`MainWindow`] with a docked tool window, drawn in a headless window.

use std::{fs, path::PathBuf};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, DockSide, DockingService, DocumentWell, MainWindow, SolutionService, StatusMessage, ToolWindowEntry, ToolWindowId, ToolbarButton,
    main_menus, register_docking_commands, register_shell_commands, register_tool_window, tool_window as tool_window_registration, toolbar_separator,
};
use rustide_workspace::HostLaunchOptions;

/// The test tool window's identifier.
const TOOLS: ToolWindowId = ToolWindowId::new("tools");

/// A tool window whose content is one toolbar.
struct ToolbarWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for ToolbarWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ToolbarWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .child(ToolbarButton::new(CommandId::new("test.plain"), "collapse-all", "Plain"))
            .child(toolbar_separator(context))
            .child(ToolbarButton::new(CommandId::new("test.checked"), "file-nesting", "Checked").with_drop_down().checked(true))
    }
}

/// Opens an empty solution in a service whose language host cannot start, and waits for it to load.
fn loaded_service(context: &mut TestAppContext, path: PathBuf) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let (signal, done) = async_channel::bounded::<()>(1);
    let subscription = context.update(|app| {
        app.observe(&service, move |service, app| {
            if service.read(app).session().is_some() && !service.read(app).is_loading() {
                signal.close();
            }
        })
    });
    service.update(context, |service, service_context| service.open(path, service_context));
    context.executor().allow_parking();
    let outcome = context.foreground_executor().block_test(done.recv());
    assert!(matches!(outcome, Err(async_channel::RecvError)), "the signal is only ever closed");
    drop(subscription);
    service
}

#[test]
fn render_when_a_tool_window_is_docked_should_draw_its_frame_and_run_its_buttons() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.plain"), "Plain").not_implemented(), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.checked"), "Checked").not_implemented(), None)
        })
        .expect("the ids are new");
    let tool_window = context.update(|app| app.new(|view_context| ToolbarWindow { focus_handle: view_context.focus_handle() }));
    let entry = context.update(|app| ToolWindowEntry::new("Tools", &tool_window, app));
    let metrics = Theme::dark().metrics;
    let docking = context.update(|app| app.new(|_| DockingService::new(metrics.side_pane_width_fraction)));
    context
        .update(|app| {
            register_docking_commands(app, &docking)?;
            let show = Command::new(CommandId::new("test.show-tools"), "Tools");
            register_tool_window(app, &docking, TOOLS, tool_window_registration(entry.clone(), DockSide::Right), show)
        })
        .expect("the ids are new");
    let (_main_window, window) = context.add_window_view(|window, window_context| {
        MainWindow::new(solution.clone(), docking.clone(), window_context.new(|_| DocumentWell::new()), window, window_context)
    });
    window.update(|window, app| window.focus(entry.focus_handle(), app));
    window.run_until_parked();
    let margin = metrics.frame_margin.get();
    let window_width = f32::from(window.update(|window, _| window.viewport_size().width));
    let pane_width = (window_width - 2.0 * margin - metrics.splitter_width.get()) * metrics.side_pane_width_fraction;
    let pane_left = window_width - margin - pane_width;
    let dock_top = 34.0 + 24.0 + 13.0;
    let toolbar_y = px(dock_top + 18.0 + 11.0);
    let first_button = point(px(pane_left + 14.0), toolbar_y);

    // Act
    window.simulate_mouse_move(first_button, None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(first_button, Modifiers::none());
    window.run_until_parked();
    let after_button = window.update(|_, app| StatusMessage::text(app));
    window.simulate_click(point(px(window_width - margin - 10.0), px(dock_top + 10.0)), Modifiers::none());
    window.run_until_parked();
    let is_open_after_close = context.read(|app| docking.read(app).layout().is_open(TOOLS));

    // Assert
    assert_eq!(entry.title().as_ref(), "Tools");
    assert_eq!(after_button.as_ref(), "Plain is not available in Rustide yet.");
    assert!(!is_open_after_close, "DOCK-025: the close button closes the tool window");
    assert_eq!(main_menus().len(), 13);
}

#[test]
fn render_when_close_solution_runs_should_forget_the_solution() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    context.update(|app| register_shell_commands(app, &solution, &documents)).expect("the ids are new");
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    let (_main_window, window) =
        context.add_window_view(|window, window_context| MainWindow::new(solution.clone(), docking, documents, window, window_context));
    window.run_until_parked();

    // Act
    window.update(|_, app| CommandDispatcher::run(CommandId::new("file.close-solution"), &CommandArguments::default(), app));
    window.run_until_parked();

    // Assert
    assert!(window.update(|_, app| solution.read(app).session().is_none()));
}
