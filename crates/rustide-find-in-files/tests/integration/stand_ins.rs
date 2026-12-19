//! What other features bring that the windows of Find in Files meet: Solution Explorer's tool window, which "Find and Replace" docks beside, and a build, which
//! has Ctrl+Break too. Only their names and their shortcut are theirs.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, Global, InteractiveElement as _, IntoElement, Render, Styled as _, Window, div};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_user_interface::{CommandDispatcher, DockSide, DockingService, ToolWindowEntry, ToolWindowId, register_tool_window, tool_window};

/// The tool window of Solution Explorer.
pub(crate) const EXPLORER: ToolWindowId = ToolWindowId::new("solution-explorer");

/// Cancels the build.
const CANCEL_BUILD: CommandId = CommandId::new("build.cancel");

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

/// Whether a build runs. It runs until it is cancelled.
pub(crate) struct StandInBuild(bool);

impl Global for StandInBuild {}

impl StandInBuild {
    /// Starts a build.
    pub(crate) fn start(app: &mut App) {
        app.set_global(Self(true));
    }

    /// Returns whether a build runs.
    pub(crate) fn is_running(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|build| build.0)
    }
}

/// Registers the window in `docking` and the command that cancels the build, which is enabled while one runs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
pub(crate) fn register_stand_ins(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let view = app.new(|context| StandInWindow { focus_handle: context.focus_handle() });
    let entry = ToolWindowEntry::new("Solution Explorer", &view, app);
    let show = Command::new(CommandId::new("view.solution-explorer"), "Solution Explorer");
    register_tool_window(app, docking, EXPLORER, tool_window(entry, DockSide::Right), show)?;
    let cancel = Rc::new(|_: &_, handler_app: &mut App| {
        handler_app.set_global(StandInBuild(false));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CANCEL_BUILD, "Cancel").with_shortcut("Ctrl+Break"), Some(cancel))?;
    CommandDispatcher::set_enablement(app, CANCEL_BUILD, Rc::new(StandInBuild::is_running));
    Ok(())
}
