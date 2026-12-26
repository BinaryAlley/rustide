//! Registering what creates projects: [`register_project_creation`].

use gpui::{App, Entity};
use rustide_user_interface::{RegistrationError, SolutionService};

use crate::ProjectCreationOptions;

/// Registers the commands and states that list the kinds of projects and create a project, in a new solution or in the open one of `solution`
/// (NEWPROJ-089 to NEWPROJ-100). It comes after [`crate::register_new_project`].
///
/// Nothing is registered yet, so the commands stay marked as not implemented.
///
/// # Errors
///
/// Returns what is registered already.
#[expect(clippy::unnecessary_wraps, reason = "the signature is for the registration that is still to be written, which can fail")]
pub const fn register_project_creation(
    _app: &mut App,
    _solution: &Entity<SolutionService>,
    _options: &ProjectCreationOptions,
) -> Result<(), RegistrationError> {
    Ok(())
}
