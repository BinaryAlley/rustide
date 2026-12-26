//! The [`ProjectWork`] type.

use gpui::{App, Global};
use rustide_user_interface::{DebugService, SolutionBuilds};

/// The name under which builds are held off while a project is being added or created.
const HOLDER: &str = "new-project";

/// Why no project is added or created while one is being added (NEWPROJ-066).
pub(crate) const ADDING: &str = "Another project is being added to the solution.";

/// Why no project is added or created while a program is being debugged (NEWPROJ-066).
pub(crate) const DEBUGGING: &str = "A program is being debugged, so no project can be added until the debugging session has ended.";

/// What goes on now that gets a project into a solution: one addition or one creation at a time, during which no build starts (NEWPROJ-066, NEWPROJ-090).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ProjectWork {
    /// Nothing.
    #[default]
    None,
    /// A project that is on the disk already is being added.
    Adding,
    /// A project is being created.
    Creating,
}

impl Global for ProjectWork {}

impl ProjectWork {
    /// Checks that no such work goes on, and neither a build nor a debugging session.
    ///
    /// # Errors
    ///
    /// Returns what does.
    pub(crate) fn check_can_begin(app: &App) -> Result<(), String> {
        let reason = match app.try_global::<Self>().copied().unwrap_or_default() {
            Self::Adding => ADDING,
            Self::Creating => "Another project is being created.",
            Self::None if SolutionBuilds::is_running(app) => "The solution is being built. A project can be added when the build has ended.",
            Self::None if DebugService::can_stop(app) => DEBUGGING,
            Self::None => return Ok(()),
        };
        Err(reason.to_owned())
    }

    /// Says that this goes on from now on, and holds builds off.
    pub(crate) fn begin(self, app: &mut App) {
        app.set_global(self);
        let reason = match self {
            Self::None => return,
            Self::Adding => "A project is being added to the solution.",
            Self::Creating => "A project is being created.",
        };
        SolutionBuilds::hold(app, HOLDER, reason);
    }

    /// Returns whether an addition or a creation goes on.
    pub(crate) fn is_going_on(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|work| *work != Self::None)
    }

    /// Says that nothing goes on any more, and lets builds start again.
    pub(crate) fn end(app: &mut App) {
        app.set_global(Self::None);
        SolutionBuilds::release(app, HOLDER);
    }
}
