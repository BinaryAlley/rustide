//! Deleting, disabling and enabling the breakpoints that the Breakpoints window shows (BREAKPOINT-064, BREAKPOINT-065, BREAKPOINT-077).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::Command;
use rustide_user_interface::{
    BreakpointId, CommandDispatcher, CommandHandler, FileAccess, Question, QuestionKind, QuestionService, RegistrationError, SettingsRegistry, StatusMessage,
};

use crate::{
    breakpoint_settings::ASK_BEFORE_DELETING_ALL,
    breakpoints_view::BreakpointsView,
    changing_all::{CHANGES_EVERY_FILE, NO, OTHERS_STAY, YES},
    window_commands::{DELETE_SHOWN, DISABLE_SHOWN, ENABLE_SHOWN, enable_when},
};

/// Whether the breakpoints that the window shows are deleted.
const DELETE_SHOWN_QUESTION: QuestionKind = QuestionKind {
    id: "breakpoints.delete-shown",
    description: "Whether the breakpoints that the Breakpoints window shows are deleted.",
    answers: &[YES, NO],
    user_only: Some("Only the user can decide that these breakpoints are deleted, because that cannot be undone."),
};

/// Deletes the breakpoints of `view` that the search leaves, after a question unless the user does not want one. The user is always asked when an agent wants
/// it, and what the agent is not given stays.
///
/// # Errors
///
/// Returns that there is none, or why nobody can be asked now.
fn ask_and_delete(view: &Entity<BreakpointsView>, app: &mut App) -> Result<(), String> {
    let this = view.read(app);
    let ids: Vec<BreakpointId> = this.rows(app).found().iter().map(|(id, _)| *id).collect();
    if ids.is_empty() {
        return Err("There are no breakpoints.".to_owned());
    }
    let (service, is_searching) = (this.service().clone(), !this.view().search.is_empty());
    let is_user = FileAccess::now(app).is_unrestricted();
    if is_user && !SettingsRegistry::get(app, &ASK_BEFORE_DELETING_ALL) {
        service.update(app, |breakpoints, context| breakpoints.remove(&ids, context));
        return Ok(());
    }
    let sentence = match (is_user, is_searching) {
        (true, false) => "All breakpoints will be deleted, also those in files that are not open.",
        (true, true) => "All breakpoints that match the search will be deleted, also those in files that are not open.",
        (false, false) => "All breakpoints in the files that the AI agent may use will be deleted.",
        (false, true) => "All breakpoints that match the search, in the files that the AI agent may use, will be deleted.",
    };
    let question = Question {
        kind: DELETE_SHOWN_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Delete All Breakpoints".into(),
        text: format!("{sentence} This cannot be undone. Do you want that?").into(),
        items: Vec::new(),
        note: None,
        labels: vec![(YES.id, "Yes".into()), (NO.id, "No".into())],
    };
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == YES.id {
            service.update(answer_app, |breakpoints, context| breakpoints.remove(&ids, context));
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}

/// Registers the commands that change all breakpoints that `view` shows, and the question of the first.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_changing_shown(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), RegistrationError> {
    QuestionService::register(app, DELETE_SHOWN_QUESTION)?;
    let deleted = view.clone();
    let delete = Command::new(DELETE_SHOWN, "Delete All Breakpoints Shown").with_icon("delete-all-breakpoints").with_agent_access(CHANGES_EVERY_FILE);
    CommandDispatcher::register(app, delete, Some(Rc::new(move |_, run_app| ask_and_delete(&deleted, run_app))))?;
    let switching = [
        (Command::new(DISABLE_SHOWN, "Disable All Breakpoints Shown").with_icon("disable-all-breakpoints"), false),
        (Command::new(ENABLE_SHOWN, "Enable All Breakpoints Shown").with_icon("disable-all-breakpoints"), true),
    ];
    for (command, is_on) in switching {
        let switched = view.clone();
        let switch: CommandHandler = Rc::new(move |_, run_app| {
            let this = switched.read(run_app);
            let (ids, service) = (this.found_where(!is_on, run_app), this.service().clone());
            service.update(run_app, |breakpoints, context| breakpoints.set_enabled(&ids, is_on, context));
            if !FileAccess::now(run_app).is_unrestricted() {
                StatusMessage::set(run_app, OTHERS_STAY);
            }
            Ok(())
        });
        CommandDispatcher::register(app, command.with_agent_access(CHANGES_EVERY_FILE), Some(switch))?;
    }
    enable_when(app, view, &[DELETE_SHOWN], BreakpointsView::has_found);
    enable_when(app, view, &[DISABLE_SHOWN], BreakpointsView::has_enabled);
    enable_when(app, view, &[ENABLE_SHOWN], |this, asked_app| this.rows(asked_app).found().iter().any(|(_, is_on)| !*is_on));
    Ok(())
}
