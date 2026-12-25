//! Stand-ins for the Output window and the Error List, which belong to other features: they have the same ids and nothing in them. Building knows those windows
//! by their ids only (AGENTS.md rules 57 and 60).

use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, Styled as _, Window, div};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{DockSide, DockTarget, GroupPosition, ToolWindowEntry, ToolWindowId, register_tool_window, tool_window};

use crate::build_shell::BuildShell;

/// The Output window.
pub(crate) const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// The Error List.
pub(crate) const ERROR_LIST: ToolWindowId = ToolWindowId::new("error-list");

/// The window Diagnostic Tools.
pub(crate) const DIAGNOSTIC_TOOLS: ToolWindowId = ToolWindowId::new("diagnostic-tools");

/// The Call Stack, which is closed until a session opens it.
pub(crate) const CALL_STACK: ToolWindowId = ToolWindowId::new("call-stack");

/// A tool window that has nothing to do with building.
pub(crate) const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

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

/// Adds the windows to `shell`, each with the command of the View menu that shows it: the explorer at the right, and the Error List and the Output window as
/// tabs of one group at the bottom (BUILDBASE-002), of which the Error List is in front. The user works in the explorer.
///
/// # Errors
///
/// Returns why a window could not be added or docked.
pub(crate) fn add_windows(shell: &BuildShell) -> Result<(), String> {
    shell.context.update(|app| {
        let windows = [
            (ERROR_LIST, "Error List", DockSide::Bottom, "view.error-list"),
            (OUTPUT, "Output", DockSide::Bottom, "view.output"),
            (EXPLORER, "Explorer", DockSide::Right, "test.show-explorer"),
            (CALL_STACK, "Call Stack", DockSide::Bottom, "test.show-call-stack"),
        ];
        for (id, title, side, show) in windows {
            let view = app.new(|context| StandInWindow { focus_handle: context.focus_handle() });
            let entry = ToolWindowEntry::new(title, &view, app);
            let window = tool_window(entry, side);
            let placed = if id == CALL_STACK { window.closed_at_first() } else { window };
            register_tool_window(app, &shell.docking, id, placed, Command::new(CommandId::new(show), title)).map_err(|error| error.to_string())?;
        }
        shell.docking.update(app, |docking, context| {
            let group = docking.layout().group_of(ERROR_LIST).map(|group| group.id).ok_or("the Error List has no place")?;
            docking.dock(OUTPUT, DockTarget::Group { group, position: GroupPosition::Center }, context).map_err(|error| error.to_string())?;
            for id in [ERROR_LIST, EXPLORER] {
                docking.show(id, context).map_err(|error| error.to_string())?;
            }
            Ok(())
        })
    })
}

/// Adds the window Diagnostic Tools to `shell`, which is closed at first and belongs at the right.
///
/// # Errors
///
/// Returns why the window could not be added.
pub(crate) fn add_diagnostic_tools(shell: &BuildShell) -> Result<(), String> {
    shell.context.update(|app| {
        let view = app.new(|context| StandInWindow { focus_handle: context.focus_handle() });
        let entry = ToolWindowEntry::new("Diagnostic Tools", &view, app);
        let command = Command::new(CommandId::new("view.diagnostic-tools"), "Show Diagnostic Tools");
        register_tool_window(app, &shell.docking, DIAGNOSTIC_TOOLS, tool_window(entry, DockSide::Right).closed_at_first(), command)
            .map_err(|error| error.to_string())
    })
}

/// Returns whether the window `id` can be seen: it is open, in front of the other tabs of its group, and not hidden to an edge of the main window.
pub(crate) fn is_in_sight(shell: &BuildShell, id: ToolWindowId) -> bool {
    shell.context.read(|app| {
        let service = shell.docking.read(app);
        let layout = service.layout();
        let is_in_front = layout.group_of(id).and_then(|group| layout.shown_window(group)) == Some(id);
        is_in_front && (!layout.is_auto_hidden(id) || service.slid_out() == Some(id))
    })
}

/// Returns the window that the user works in.
pub(crate) fn window_in_use(shell: &BuildShell) -> Option<ToolWindowId> {
    shell.context.read(|app| shell.docking.read(app).active())
}
