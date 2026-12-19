//! Answering automation requests from the registered commands and states.

use gpui::App;
use rustide_commands::{
    AgentAccess, AgentConnectionId, AgentPermission, Command, CommandArguments, CommandAvailability, CommandOrigin, CommandOutcome, ParameterKind,
    PermissionNeed,
};
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, StatePart, StateRegistry, StatusMessage};

use crate::{
    AgentAccessDescription, ArgumentValues, AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType,
    PermissionDescription, RunOutcome, StateDescription,
};

/// Answers `request` from the commands and states registered in `app`. Running a command here is the same as a user
/// choosing it (AGENTS.md rule 63), except that a command which needs a permission, or is for the user only, does not run.
/// Rustide does not know through which connection the request came, so a question that it leads to stays open until it is answered.
///
/// Every permission is off until there are settings that hold the user's choices (ADR 0006, point 9).
pub fn answer_request(request: AutomationRequest, app: &mut App) -> AutomationResponse {
    answer_request_with(request, &|_| false, app)
}

/// Answers `request`, which came through `connection`, as [`answer_request`] does.
pub(crate) fn answer_request_of(connection: AgentConnectionId, request: AutomationRequest, app: &mut App) -> AutomationResponse {
    answer(CommandOrigin::Agent(Some(connection)), request, &|_| false, app)
}

/// Answers `request` as [`answer_request`] does, with the permissions on that `is_on` says are.
pub(crate) fn answer_request_with(request: AutomationRequest, is_on: &dyn Fn(&AgentPermission) -> bool, app: &mut App) -> AutomationResponse {
    answer(CommandOrigin::Agent(None), request, is_on, app)
}

/// Answers the `request` of `agent`, with the permissions on that `is_on` says are.
///
/// This is the one place that checks what agents may do, whether they reach Rustide attached, headless or directly (ADR 0006, point 5). The check comes before
/// any other, so a refusal is the same whatever the arguments and the state are, and nothing has happened.
fn answer(agent: CommandOrigin, request: AutomationRequest, is_on: &dyn Fn(&AgentPermission) -> bool, app: &mut App) -> AutomationResponse {
    match request {
        AutomationRequest::ListCommands => {
            AutomationResponse::Commands { commands: CommandDispatcher::commands(app).iter().map(|command| describe_command(command, is_on)).collect() }
        }
        AutomationRequest::RunCommand { command, arguments } => {
            let Some(registered) = CommandDispatcher::commands(app).into_iter().find(|registered| registered.id.as_str() == command) else {
                return AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand };
            };
            let arguments: CommandArguments = arguments.into_iter().collect();
            if let Err(message) = check_access(CommandDispatcher::agent_needs(app, &registered, &arguments), is_on) {
                return AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } };
            }
            let outcome = CommandDispatcher::run_for(app, agent, |agent_app| CommandDispatcher::run(registered.id, &arguments, agent_app));
            AutomationResponse::CommandRun { outcome: run_outcome(outcome, app) }
        }
        AutomationRequest::ListStates => AutomationResponse::States {
            states: StateRegistry::states(app)
                .into_iter()
                .map(|(id, description)| StateDescription { id: id.to_owned(), description: description.to_owned(), is_long: StateRegistry::is_long(app, id) })
                .collect(),
        },
        AutomationRequest::ReadState { state, start, count } => read_state(state, start, count, app),
    }
}

/// Returns the state `state`, or the part of it that `start` and `count` ask for. A state that is not long refuses both (LONGSTATE-014).
fn read_state(state: String, start: Option<usize>, count: Option<usize>, app: &App) -> AutomationResponse {
    if let Some(value) = StateRegistry::read_part(app, &state, StatePart::new(start, count)) {
        return AutomationResponse::State { state, value };
    }
    let argument = start.map(|_| "start").or_else(|| count.map(|_| "count"));
    if let Some(argument) = argument.filter(|_| StateRegistry::states(app).iter().any(|(id, _)| *id == state)) {
        return AutomationResponse::Error { message: format!("the state {state} is always read whole and takes no {argument}") };
    }
    match StateRegistry::read(app, &state) {
        Some(value) => AutomationResponse::State { state, value },
        None => AutomationResponse::Error { message: format!("no state is registered as {state}") },
    }
}

/// Checks that an agent may run a command that needs `needs` now, with the permissions on that `is_on` says are.
///
/// # Errors
///
/// Returns why it may not. The message names only the permissions that are missing (MCPOPTIONS-043).
fn check_access(needs: Result<Vec<&'static AgentPermission>, &'static str>, is_on: &dyn Fn(&AgentPermission) -> bool) -> Result<(), String> {
    let needs = needs.map_err(|reason| format!("This did not run. {reason}"))?;
    let missing: Vec<&str> = needs.into_iter().filter(|permission| !is_on(permission)).map(|permission| permission.name).collect();
    match missing.as_slice() {
        [] => Ok(()),
        [name] => Err(format!("This did not run. It needs the permission {name}, which is off for AI agents. Only the user can turn it on.")),
        [names @ .., last] => {
            let names = names.join(", ");
            Err(format!("This did not run. It needs the permissions {names} and {last}, which are off for AI agents. Only the user can turn them on."))
        }
    }
}

/// Returns how automation shows the access `access` of a command, with the permissions on that `is_on` says are.
fn describe_access(access: AgentAccess, is_on: &dyn Fn(&AgentPermission) -> bool) -> AgentAccessDescription {
    match access {
        AgentAccess::Harmless => AgentAccessDescription::Harmless,
        AgentAccess::DependsOnState { explanation } => AgentAccessDescription::DependsOnState { explanation: explanation.to_owned() },
        AgentAccess::UserOnly { reason } => AgentAccessDescription::UserOnly { reason: reason.to_owned() },
        AgentAccess::NeedsPermissions(needs) => {
            AgentAccessDescription::NeedsPermissions { permissions: needs.iter().map(|need| describe_need(need, is_on)).collect() }
        }
    }
}

/// Returns how automation shows `need`.
fn describe_need(need: &PermissionNeed, is_on: &dyn Fn(&AgentPermission) -> bool) -> PermissionDescription {
    let permission = need.permission();
    PermissionDescription {
        name: permission.name.to_owned(),
        description: permission.description.to_owned(),
        is_on: is_on(permission),
        for_argument: match need {
            PermissionNeed::Always(_) => None,
            PermissionNeed::ForArgument { parameter, values, .. } => {
                Some(ArgumentValues { parameter: (*parameter).to_owned(), values: values.iter().map(|value| (*value).to_owned()).collect() })
            }
        },
    }
}

/// Returns how automation shows `command`, with the permissions on that `is_on` says are.
fn describe_command(command: &Command, is_on: &dyn Fn(&AgentPermission) -> bool) -> CommandDescription {
    CommandDescription {
        id: command.id.as_str().to_owned(),
        label: command.label.to_owned(),
        shortcut: command.shortcut.map(str::to_owned),
        is_implemented: command.availability == CommandAvailability::Available,
        parameters: command
            .parameters
            .iter()
            .map(|parameter| ParameterDescription {
                name: parameter.name.to_owned(),
                description: parameter.description.to_owned(),
                parameter_type: match parameter.kind {
                    ParameterKind::Text => ParameterType::Text,
                    ParameterKind::Path => ParameterType::Path,
                },
                is_required: parameter.is_required,
            })
            .collect(),
        agent_access: describe_access(command.agent_access, is_on),
    }
}

/// Returns the automation outcome of a command run that ended with `outcome`.
fn run_outcome(outcome: CommandOutcome, app: &App) -> RunOutcome {
    match outcome {
        CommandOutcome::Completed => RunOutcome::Completed { status_message: StatusMessage::text(app).to_string() },
        CommandOutcome::Started { operation } => RunOutcome::Started { operation },
        CommandOutcome::Asked { question } => RunOutcome::Asked {
            question,
            message: format!(
                "Question {question} is open, and nothing that it is about has been done yet. Read the state shell.question and answer with the command {ANSWER_QUESTION}, or wait until the user has answered."
            ),
        },
        CommandOutcome::NotImplemented { message } => RunOutcome::NotImplemented { message },
        CommandOutcome::Failed { message } => RunOutcome::Failed { message },
        CommandOutcome::Unknown => RunOutcome::UnknownCommand,
    }
}

#[cfg(test)]
#[path = "../tests/unit/automation_host.rs"]
mod tests;
