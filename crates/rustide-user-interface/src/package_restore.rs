//! The way to restore the packages of the open solution, for every feature: [`RESTORE_PACKAGES`] and [`restore_packages`].

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};

use crate::CommandDispatcher;

/// Restores the packages of the open solution (RESTORE-022). The feature that builds brings the command.
pub const RESTORE_PACKAGES: CommandId = CommandId::new("packages.restore");

/// Restores the packages of the open solution, for whoever is behind what runs right now. A feature calls this after it has changed what packages the solution
/// needs, such as by adding a project or a reference (NEWPROJ-062). It returns once the restore has started.
///
/// # Errors
///
/// Returns why nothing is restored, for the result of the feature: an agent lacks Run Programs, a restore or a build runs already, or restoring is switched
/// off. What the feature did stays, without its packages.
pub fn restore_packages(app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(RESTORE_PACKAGES, &CommandArguments::default(), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err("Rustide runs without the feature that restores packages here.".to_owned()),
    }
}
