//! The way to restore the packages of the open solution, for every feature: [`RESTORE_PACKAGES`], [`restore_packages`] and, for the features that change what
//! packages the solution needs, [`restore_packages_after_change`] with [`with_restore_refusal`].

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use serde_json::Value;

use crate::CommandDispatcher;

/// Restores the packages of the open solution (RESTORE-022). The feature that builds brings the command.
pub const RESTORE_PACKAGES: CommandId = CommandId::new("packages.restore");

/// Restores the packages of the open solution, for whoever is behind what runs right now. It returns once the restore has started.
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

/// Restores the packages as [`restore_packages`] does, after a feature has changed what packages the solution needs, such as by adding a project or a reference
/// (NEWPROJ-062, REFS-011). The feature has succeeded whether they are restored or not. Returns why they are not, for its state ([`with_restore_refusal`]).
///
/// `tell` is given that reason when a person is behind the change, and says it in the status bar. The user has not asked for what an agent lacks, and the
/// status bar may say then that Rustide waits for a person, which has to stay (MCPOPTIONS-065).
pub fn restore_packages_after_change(app: &mut App, tell: impl FnOnce(&str, &mut App)) -> Option<String> {
    let refusal = restore_packages(app).err()?;
    match CommandDispatcher::origin(app) {
        CommandOrigin::User => tell(&refusal, app),
        CommandOrigin::Agent(_) | CommandOrigin::Rustide => {}
    }
    Some(refusal)
}

/// Returns `state`, the object in which a feature tells of one change, with `refusal` as `restoreRefusal` when the packages were not restored after it.
pub fn with_restore_refusal(mut state: Value, refusal: Option<&str>) -> Value {
    if let Some((fields, reason)) = state.as_object_mut().zip(refusal) {
        fields.insert("restoreRefusal".to_owned(), reason.into());
    }
    state
}
