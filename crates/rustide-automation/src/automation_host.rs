//! Answering automation requests from the registered commands and states.

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{
    AgentAccess, AgentConnectionId, Command, CommandArguments, CommandAvailability, CommandError, CommandOrigin, CommandOutcome, ParameterKind, PermissionNeed,
};
use rustide_user_interface::{ANSWER_QUESTION, AgentPermissions, CommandDispatcher, StatePart, StateRegistry, StatusMessage};

use crate::{
    AgentAccessDescription, ArgumentValues, AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType,
    PermissionDescription, RunOutcome, StateDescription,
};

/// Answers `request` from the commands and states registered in `app`. Running a command here is the same as a user
/// choosing it (AGENTS.md rule 63), except that a command which needs a permission that the user has not switched on, or is for the user only, does not run.
/// Rustide does not know through which connection the request came, so a question that it leads to stays open until it is answered.
pub fn answer_request(request: AutomationRequest, app: &mut App) -> AutomationResponse {
    answer(CommandOrigin::Agent(None), request, app)
}

/// Answers `request`, which came through `connection`, as [`answer_request`] does.
pub(crate) fn answer_request_of(connection: AgentConnectionId, request: AutomationRequest, app: &mut App) -> AutomationResponse {
    answer(CommandOrigin::Agent(Some(connection)), request, app)
}

/// Answers the `request` of `agent`.
///
/// Whether agents reach Rustide attached, headless or directly, they all come through here (ADR 0006, point 5). [`CommandDispatcher::run`] checks what they may
/// do, also for the commands that a command runs. Everything here is done for the agent, reading a state too, so that a state which is kept from agents knows
/// that one of them reads it (DEBUGRUN-082).
fn answer(agent: CommandOrigin, request: AutomationRequest, app: &mut App) -> AutomationResponse {
    CommandDispatcher::run_for(app, agent, |agent_app| answer_now(request, agent_app))
}

/// Answers `request`, once the agent is behind what happens.
fn answer_now(request: AutomationRequest, app: &mut App) -> AutomationResponse {
    match request {
        AutomationRequest::ListCommands => {
            let names_on = AgentPermissions::names_on(app);
            AutomationResponse::Commands { commands: CommandDispatcher::commands(app).iter().map(|command| describe_command(command, &names_on)).collect() }
        }
        AutomationRequest::RunCommand { command, arguments } => {
            let Some(registered) = CommandDispatcher::commands(app).into_iter().find(|registered| registered.id.as_str() == command) else {
                return AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand };
            };
            if let Some(name) = arguments.keys().find(|name| registered.feature_parameters.iter().any(|parameter| parameter.name == name.as_str())) {
                let message = CommandError::UnknownArgument { id: registered.id, name: name.clone() }.to_string();
                return AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } };
            }
            let arguments: CommandArguments = arguments.into_iter().collect();
            let outcome = CommandDispatcher::run(registered.id, &arguments, app);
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

/// Returns how automation shows the access `access` of a command, with the permissions on that are called `names_on`.
fn describe_access(access: AgentAccess, names_on: &BTreeSet<&'static str>) -> AgentAccessDescription {
    match access {
        AgentAccess::Harmless => AgentAccessDescription::Harmless,
        AgentAccess::DependsOnState { explanation } => AgentAccessDescription::DependsOnState { explanation: explanation.to_owned() },
        AgentAccess::UserOnly { reason } => AgentAccessDescription::UserOnly { reason: reason.to_owned() },
        AgentAccess::NeedsPermissions(needs) => {
            AgentAccessDescription::NeedsPermissions { permissions: needs.iter().map(|need| describe_need(need, names_on)).collect() }
        }
    }
}

/// Returns how automation shows `need`.
fn describe_need(need: &PermissionNeed, names_on: &BTreeSet<&'static str>) -> PermissionDescription {
    let permission = need.permission();
    PermissionDescription {
        name: permission.name.to_owned(),
        description: permission.description.to_owned(),
        is_on: names_on.contains(permission.name),
        for_argument: match need {
            PermissionNeed::Always(_) => None,
            PermissionNeed::ForArgument { parameter, values, .. } => {
                Some(ArgumentValues { parameter: (*parameter).to_owned(), values: values.iter().map(|value| (*value).to_owned()).collect() })
            }
        },
    }
}

/// Returns how automation shows `command`, with the permissions on that are called `names_on`.
fn describe_command(command: &Command, names_on: &BTreeSet<&'static str>) -> CommandDescription {
    CommandDescription {
        id: command.id.as_str().to_owned(),
        label: command.full_label().to_owned(),
        shortcut: command.shortcut.map(str::to_owned),
        is_implemented: command.availability != CommandAvailability::NotImplemented,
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
        agent_access: describe_access(command.agent_access, names_on),
        result_note: command.result_note.map(str::to_owned),
    }
}

/// Returns the automation outcome of a command run that ended with `outcome`.
fn run_outcome(outcome: CommandOutcome, app: &App) -> RunOutcome {
    match outcome {
        CommandOutcome::Completed => RunOutcome::Completed { status_message: StatusMessage::text_for_reader(app).to_string() },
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
