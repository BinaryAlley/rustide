//! [`GitWindow`]: the main window around a [`GitShell`], for the tests of what a person sees of Git.

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, Pixels, Render, Styled as _,
    VisualTestContext, Window, div, px,
};
use rustide_commands::{Command, CommandId};
use rustide_git::{GitService, RepositorySnapshot};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, DockSide, DockingService, MainWindow, StateRegistry, ToolWindowEntry, ToolWindowId, install_key_bindings, register_docking_commands,
    register_shell_states, register_tool_window, to_color, tool_window,
};
use serde_json::Value;

use crate::git_shell::GitShell;

/// A tool window with nothing in it.
struct StandInWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for StandInWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for StandInWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle)
    }
}

/// The main window with the repository of the open solution.
pub(crate) struct GitWindow {
    /// The solution, its documents and the Git service.
    pub(crate) shell: GitShell,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The main window.
    pub(crate) window: VisualTestContext,
}

impl GitWindow {
    /// Opens the main window around `shell`.
    ///
    /// # Errors
    ///
    /// Returns why the shell's own commands and states could not be registered.
    pub(crate) fn new(shell: GitShell) -> Result<Self, String> {
        Self::with_tool_windows(shell, |_, _, _| Ok(()))
    }

    /// Opens the main window around `shell` with the tool windows that `add` registers.
    ///
    /// # Errors
    ///
    /// Returns why the shell's own commands and states, or the tool windows, could not be registered.
    pub(crate) fn with_tool_windows(
        mut shell: GitShell,
        add: impl FnOnce(&mut App, &Entity<GitService>, &Entity<DockingService>) -> Result<(), String>,
    ) -> Result<Self, String> {
        let service = shell.service.clone().ok_or("the service is gone")?;
        let docking = shell.context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_states(app, &shell.solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            add(app, &service, &docking)?;
            Ok::<_, String>(docking)
        })?;
        shell.context.update(install_key_bindings);
        let (solution, window_docking, documents) = (shell.solution.clone(), docking.clone(), shell.documents.clone());
        let (_main_window, opened) =
            shell.context.add_window_view(move |window, window_context| MainWindow::new(solution, window_docking, documents, window, window_context));
        let window = opened.clone();
        window.run_until_parked();
        Ok(Self { shell, docking, window })
    }

    /// Opens the main window with the solution `Shop` open, whose repository was read once and is in the state `snapshot`.
    ///
    /// # Errors
    ///
    /// Returns why that could not be set up.
    pub(crate) fn with_snapshot(snapshot: &RepositorySnapshot) -> Result<Self, String> {
        Self::new(GitShell::with_snapshot(snapshot)?)
    }

    /// Adds an empty tool window `id` that the command `show` shows, and closes it.
    ///
    /// # Errors
    ///
    /// Returns why it could not be added.
    pub(crate) fn add_stand_in(&mut self, id: ToolWindowId, show: &'static str) -> Result<(), String> {
        self.shell.context.update(|app| {
            let view = app.new(|context| StandInWindow { focus_handle: context.focus_handle() });
            let entry = tool_window(ToolWindowEntry::new(show, &view, app), DockSide::Right);
            register_tool_window(app, &self.docking, id, entry, Command::new(CommandId::new(show), show)).map_err(|error| error.to_string())
        })?;
        self.shell.run("window.close-tool-window", &[("toolWindow", id.as_str())]);
        self.window.run_until_parked();
        Ok(())
    }

    /// Returns whether the tool window `id` is open.
    pub(crate) fn is_open(&self, id: ToolWindowId) -> bool {
        self.shell.context.read(|app| self.docking.read(app).layout().is_open(id))
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns where the element with the debug selector `selector` is drawn, or `None` when it is not.
    pub(crate) fn bounds(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.window.run_until_parked();
        self.window.debug_bounds(selector)
    }

    /// Clicks the middle of the element with the debug selector `selector`, and returns whether it is drawn.
    pub(crate) fn click(&mut self, selector: &'static str) -> bool {
        let Some(bounds) = self.bounds(selector) else { return false };
        self.window.simulate_click(bounds.center(), Modifiers::none());
        self.window.run_until_parked();
        true
    }

    /// Moves the pointer to the middle of the element with the debug selector `selector`, and returns whether it is drawn.
    pub(crate) fn point_at(&mut self, selector: &'static str) -> bool {
        let Some(bounds) = self.bounds(selector) else { return false };
        self.window.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        self.window.run_until_parked();
        true
    }

    /// Returns where boxes filled with `color` are painted.
    pub(crate) fn boxes_painted(&mut self, color: ThemeColor) -> Vec<Bounds<Pixels>> {
        let (quads, scale_factor) = self.window.update(|window, _| (window.painted_quads(), window.scale_factor()));
        let wanted = to_color(color);
        let filled = quads.into_iter().filter(|quad| quad.background.as_solid() == Some(wanted));
        filled.map(|quad| quad.bounds.map(|length| px(length.as_f32() / scale_factor))).collect()
    }
}
