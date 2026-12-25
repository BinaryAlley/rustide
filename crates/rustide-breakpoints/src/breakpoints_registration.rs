//! [`register_breakpoints`].

use std::path::PathBuf;

use gpui::{App, Entity};
use rustide_user_interface::{BreakpointService, DocumentWell, RegistrationError, SolutionService};

use crate::{
    breakpoint_commands::register_breakpoint_commands, breakpoint_margin::register_breakpoint_margin, breakpoint_marks::register_breakpoint_marks,
    breakpoint_settings::register_breakpoint_settings, breakpoints_state::register_breakpoints_state, changing_all::register_changing_all,
};

/// Adds breakpoints to the editors of `documents`: starts the [`BreakpointService`] for `solution`, which keeps them in `folder` or, without one, only in
/// memory, and registers the settings, the commands, the state, the marks and the margin.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when some of it is registered already.
pub fn register_breakpoints(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    folder: Option<PathBuf>,
) -> Result<(), RegistrationError> {
    let service = BreakpointService::register(app, solution, folder)?;
    register_breakpoint_settings(app)?;
    register_breakpoint_commands(app, &service, documents)?;
    register_changing_all(app, &service)?;
    register_breakpoints_state(app, &service)?;
    register_breakpoint_marks(app, &service, documents);
    register_breakpoint_margin(app, &service, documents)
}
