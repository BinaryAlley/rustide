//! The tool windows that a build brings forward, and the settings that say whether it does (BUILD-050 to BUILD-052).
//!
//! The windows belong to other features. Building knows them by their identifiers and by the commands that show them, and goes on without them.

use gpui::{App, Entity};
use rustide_commands::{CommandId, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, DockingError, DockingService, Setting, SettingsRegistry, SolutionBuilds, ToolWindowId};

/// Shows the Output window: View > Output (BUILDBASE-003).
pub(crate) const VIEW_OUTPUT: CommandId = CommandId::new("view.output");

/// Shows the Error List: View > Error List (BUILDBASE-003).
pub(crate) const VIEW_ERROR_LIST: CommandId = CommandId::new("view.error-list");

/// Whether the Output window comes forward when a build starts (BUILD-050, OPTPROJ-001).
pub(crate) const SHOW_OUTPUT_WINDOW_ON_START: Setting<bool> = Setting {
    name: "build.show-output-window-on-start",
    default: true,
    description: "Whether the Output window is shown when a build starts, unless the build is a step of something else, such as a run of tests. The keyboard focus stays where it is.",
};

/// Whether the Error List comes forward when a build fails (BUILD-051, OPTPROJ-001).
pub(crate) const SHOW_ERROR_LIST_ON_FAILURE: Setting<bool> = Setting {
    name: "build.show-error-list-on-failure",
    default: true,
    description: "Whether the Error List is shown when a build fails. The keyboard focus stays where it is, unless the build was a step of something that the user started, such as a run of tests: then it goes to the Error List.",
};

/// The Output window.
pub(crate) const OUTPUT_WINDOW: ToolWindowId = ToolWindowId::new("output");

/// The window with the tree of the solution, whose selected item says which project the rows of the Build menu name (BUILD-003).
pub(crate) const SOLUTION_EXPLORER_WINDOW: ToolWindowId = ToolWindowId::new("solution-explorer");

/// The Error List.
const ERROR_LIST_WINDOW: ToolWindowId = ToolWindowId::new("error-list");

/// How a build treats the windows, which depends on what it was started for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildWindows {
    /// The build was asked for by itself: both windows come forward, and the focus stays.
    OnItsOwn,
    /// The build is a step of what a person started and waits for: only the Error List comes forward, and takes the focus (TESTEXP-032).
    StepForUser,
    /// The build is a step of what somebody else started, such as an agent: the Error List comes forward only where it covers nothing that a person works in.
    StepForOthers,
}

impl BuildWindows {
    /// Returns how the build that is being started right now treats the windows.
    pub(crate) fn of_started_build(app: &App) -> Self {
        if !SolutionBuilds::is_step(app) {
            return Self::OnItsOwn;
        }
        match CommandDispatcher::origin(app) {
            CommandOrigin::User => Self::StepForUser,
            CommandOrigin::Agent(_) | CommandOrigin::Rustide => Self::StepForOthers,
        }
    }

    /// Brings the Output window forward because the build starts, if the user wants that and the build was asked for by itself.
    pub(crate) fn show_output_window(self, docking: &Entity<DockingService>, app: &mut App) {
        match self {
            Self::OnItsOwn if SettingsRegistry::get(app, &SHOW_OUTPUT_WINDOW_ON_START) => {
                note_missing(docking.update(app, |service, context| service.bring_forward(OUTPUT_WINDOW, context)));
            }
            Self::OnItsOwn | Self::StepForUser | Self::StepForOthers => {}
        }
    }

    /// Brings the Error List forward because the build failed, if the user wants that.
    pub(crate) fn show_error_list(self, docking: &Entity<DockingService>, app: &mut App) {
        if !SettingsRegistry::get(app, &SHOW_ERROR_LIST_ON_FAILURE) {
            return;
        }
        note_missing(docking.update(app, |service, context| match self {
            Self::OnItsOwn => service.bring_forward(ERROR_LIST_WINDOW, context),
            Self::StepForUser => service.show_to_waiting_user(ERROR_LIST_WINDOW, context),
            Self::StepForOthers => service.bring_forward_beside_user(ERROR_LIST_WINDOW, context),
        }));
    }
}

/// Takes note when `result` says that the window of a build is not there, which a build goes on without.
fn note_missing(result: Result<(), DockingError>) {
    if let Err(error) = result {
        tracing::debug!(%error, "a build has no such window to bring forward");
    }
}
