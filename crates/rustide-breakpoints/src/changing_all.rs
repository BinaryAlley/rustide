//! Deleting, disabling and enabling all breakpoints (BREAKPOINT-005, BREAKPOINT-054).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandId, PermissionNeed};
use rustide_user_interface::{
    BreakpointId, BreakpointService, CommandDispatcher, FileAccess, Question, QuestionAnswer, QuestionKind, QuestionService, RUN_PROGRAMS, RegistrationError,
    SettingsRegistry, StatusMessage,
};

use crate::breakpoint_settings::ASK_BEFORE_DELETING_ALL;

/// Deletes all breakpoints, after a question.
const DELETE_ALL: CommandId = CommandId::new("debug.delete-all-breakpoints");
/// Switches all breakpoints off.
const DISABLE_ALL: CommandId = CommandId::new("debug.disable-all-breakpoints");
/// Switches all breakpoints on.
const ENABLE_ALL: CommandId = CommandId::new("debug.enable-all-breakpoints");

/// What an agent needs to change what the user has set in every file.
pub(crate) const CHANGES_EVERY_FILE: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The answer that deletes them.
pub(crate) const YES: QuestionAnswer = QuestionAnswer { id: "yes", permissions: &[&RUN_PROGRAMS], is_default: true, is_way_out: false };

/// The answer that leaves them.
pub(crate) const NO: QuestionAnswer = QuestionAnswer { id: "no", permissions: &[], is_default: false, is_way_out: true };

/// Whether all breakpoints are deleted.
const DELETE_ALL_QUESTION: QuestionKind = QuestionKind {
    id: "debug.delete-all-breakpoints",
    description: "Whether all breakpoints are deleted, in every file.",
    answers: &[YES, NO],
    user_only: Some("Only the user can decide that all breakpoints are deleted, because that cannot be undone."),
};

/// What an agent is told that has switched all breakpoints it may use. It says the same whether there are others or not (BREAKPOINT-055).
pub(crate) const OTHERS_STAY: &str = "Breakpoints in files outside the folders AI agents may use stay as they are, if there are any.";

/// Returns the breakpoints of `service` that whoever is behind this now may use and that are enabled, or those that are not.
fn ids_where(service: &Entity<BreakpointService>, app: &App, is_enabled: bool) -> Vec<BreakpointId> {
    let access = FileAccess::now(app);
    let breakpoints = service.read(app);
    let wanted = breakpoints.all().iter().filter(|listed| listed.breakpoint.is_enabled == is_enabled && breakpoints.may_use(listed, &access));
    wanted.map(|listed| listed.id).collect()
}

/// Returns whether there is a breakpoint in `service` that whoever is behind this now may use. An agent learns nothing of the others.
fn has_any(service: &Entity<BreakpointService>, app: &App) -> bool {
    let access = FileAccess::now(app);
    let breakpoints = service.read(app);
    breakpoints.all().iter().any(|listed| breakpoints.may_use(listed, &access))
}

/// Deletes all breakpoints of `service`.
fn delete_all(service: &Entity<BreakpointService>, app: &mut App) {
    service.update(app, |this, context| {
        let ids: Vec<BreakpointId> = this.all().iter().map(|listed| listed.id).collect();
        this.remove(&ids, context);
    });
}

/// Deletes all breakpoints of `service`, after a question unless the user does not want one. The user is always asked when an agent wants it.
///
/// # Errors
///
/// Returns that there is none, or why nobody can be asked now.
fn ask_and_delete_all(service: &Entity<BreakpointService>, app: &mut App) -> Result<(), String> {
    if !has_any(service, app) {
        return Err("There are no breakpoints.".to_owned());
    }
    if FileAccess::now(app).is_unrestricted() && !SettingsRegistry::get(app, &ASK_BEFORE_DELETING_ALL) {
        delete_all(service, app);
        return Ok(());
    }
    let question = Question {
        kind: DELETE_ALL_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Delete All Breakpoints".into(),
        text: "All breakpoints will be deleted, also those in files that are not open. This cannot be undone. Do you want that?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![(YES.id, "Yes".into()), (NO.id, "No".into())],
    };
    let asked = service.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == YES.id {
            delete_all(&asked, answer_app);
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}

/// Registers the commands that change all breakpoints of `service`, and the question of the first.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_changing_all(app: &mut App, service: &Entity<BreakpointService>) -> Result<(), RegistrationError> {
    QuestionService::register(app, DELETE_ALL_QUESTION)?;
    let deleted = service.clone();
    let delete = Command::new(DELETE_ALL, "Delete All Breakpoints")
        .with_shortcut("Ctrl+Shift+F9")
        .with_icon("delete-all-breakpoints")
        .with_agent_access(CHANGES_EVERY_FILE);
    CommandDispatcher::register(app, delete, Some(Rc::new(move |_, run_app| ask_and_delete_all(&deleted, run_app))))?;
    let counted = service.clone();
    CommandDispatcher::set_enablement(app, DELETE_ALL, Rc::new(move |asked_app| has_any(&counted, asked_app)));
    let switching = [
        (Command::new(DISABLE_ALL, "Disable All Breakpoints").with_icon("disable-all-breakpoints"), true),
        (Command::new(ENABLE_ALL, "Enable All Breakpoints").with_icon("disable-all-breakpoints"), false),
    ];
    for (command, was_enabled) in switching {
        let (id, switched) = (command.id, service.clone());
        let switch = move |run_app: &mut App| {
            let ids = ids_where(&switched, run_app, was_enabled);
            switched.update(run_app, |this, context| this.set_enabled(&ids, !was_enabled, context));
            if !FileAccess::now(run_app).is_unrestricted() {
                StatusMessage::set(run_app, OTHERS_STAY);
            }
            Ok(())
        };
        CommandDispatcher::register(app, command.with_agent_access(CHANGES_EVERY_FILE), Some(Rc::new(move |_, run_app| switch(run_app))))?;
        let looked_at = service.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |asked_app| !ids_where(&looked_at, asked_app, was_enabled).is_empty()));
        let listed = service.clone();
        // Enable All takes the place of Disable All when all are disabled.
        let is_listed = move |asked_app: &App| {
            let is_any_enabled = !ids_where(&listed, asked_app, true).is_empty();
            has_any(&listed, asked_app) && is_any_enabled == was_enabled
        };
        CommandDispatcher::set_visibility(app, id, Rc::new(is_listed));
    }
    Ok(())
}
