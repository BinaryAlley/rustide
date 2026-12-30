//! The way to restore the packages of the open solution, for every feature: [`RESTORE_PACKAGES`], [`restore_packages`] and, for the features that change what
//! packages the solution needs, [`restore_packages_after_change`] with [`with_restore_refusal`]. The feature that restores brings the command, and with
//! [`set_restore_reminder`] what remembers a call that comes while it cannot restore yet.

use std::rc::Rc;

use gpui::{App, Global};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use serde_json::Value;

use crate::CommandDispatcher;

/// Restores the packages of the open solution (RESTORE-022). The feature that builds brings the command.
pub const RESTORE_PACKAGES: CommandId = CommandId::new("packages.restore");

/// Opens the NuGet window of the project whose file the argument `project` names (NUGET-071). The feature with these windows brings the command, and others,
/// such as the Solution Explorer, run it for the project that they know.
pub const MANAGE_PACKAGES: CommandId = CommandId::new("packages.manage");

/// Opens the NuGet window of the whole solution (NUGET-093). It comes with the same feature.
pub const MANAGE_SOLUTION_PACKAGES: CommandId = CommandId::new("packages.manage-solution");

/// What remembers that whoever is behind what runs right now wants the packages restored, and returns whether it does. It does so only while a restore or a
/// build runs, and only for somebody who may restore. It then restores them once after that has ended (RESTORE-045).
pub type RestoreReminder = Rc<dyn Fn(&mut App) -> bool>;

/// The application's [`RestoreReminder`].
struct MainRestoreReminder(RestoreReminder);

impl Global for MainRestoreReminder {}

/// Makes `reminder` remember the calls of [`restore_packages`] that come while a restore or a build runs. Only the feature that restores calls this.
pub fn set_restore_reminder(app: &mut App, reminder: RestoreReminder) {
    app.set_global(MainRestoreReminder(reminder));
}

/// Restores the packages of the open solution, for whoever is behind what runs right now. It returns once the restore has started, or is remembered because a
/// restore or a build runs, after which it follows.
///
/// # Errors
///
/// Returns why nothing is restored, for the result of the feature: an agent lacks Run Programs, or restoring is switched off. What the feature did stays,
/// without its packages.
pub fn restore_packages(app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(RESTORE_PACKAGES, &CommandArguments::default(), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::Failed { message } => {
            let reminder = app.try_global::<MainRestoreReminder>().map(|main| Rc::clone(&main.0));
            if reminder.is_some_and(|remember| remember(app)) { Ok(()) } else { Err(message) }
        }
        CommandOutcome::NotImplemented { message } => Err(message),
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
