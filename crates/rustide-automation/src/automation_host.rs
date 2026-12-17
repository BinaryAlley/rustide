//! Answering automation requests from the registered commands and states.

use gpui::App;
use rustide_commands::{Command, CommandArguments, CommandAvailability, CommandOutcome, ParameterKind};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};

use crate::{AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType, RunOutcome, StateDescription};

/// Answers `request` from the commands and states registered in `app`. Running a command here is the same as a user
/// choosing it (AGENTS.md rule 63).
pub fn answer_request(request: AutomationRequest, app: &mut App) -> AutomationResponse {
    match request {
        AutomationRequest::ListCommands => AutomationResponse::Commands { commands: CommandDispatcher::commands(app).iter().map(describe_command).collect() },
        AutomationRequest::RunCommand { command, arguments } => {
            let Some(id) = CommandDispatcher::commands(app).iter().map(|registered| registered.id).find(|id| id.as_str() == command) else {
                return AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand };
            };
            let outcome = CommandDispatcher::run(id, &arguments.into_iter().collect::<CommandArguments>(), app);
            AutomationResponse::CommandRun { outcome: run_outcome(outcome, app) }
        }
        AutomationRequest::ListStates => AutomationResponse::States {
            states: StateRegistry::states(app)
                .into_iter()
                .map(|(id, description)| StateDescription { id: id.to_owned(), description: description.to_owned() })
                .collect(),
        },
        AutomationRequest::ReadState { state } => match StateRegistry::read(app, &state) {
            Some(value) => AutomationResponse::State { state, value },
            None => AutomationResponse::Error { message: format!("no state is registered as {state}") },
        },
    }
}

/// Returns how automation shows `command`.
fn describe_command(command: &Command) -> CommandDescription {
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
    }
}

/// Returns the automation outcome of a command run that ended with `outcome`.
fn run_outcome(outcome: CommandOutcome, app: &App) -> RunOutcome {
    match outcome {
        CommandOutcome::Completed => RunOutcome::Completed { status_message: StatusMessage::text(app).to_string() },
        CommandOutcome::NotImplemented { message } => RunOutcome::NotImplemented { message },
        CommandOutcome::Failed { message } => RunOutcome::Failed { message },
        CommandOutcome::Unknown => RunOutcome::UnknownCommand,
    }
}

#[cfg(test)]
#[path = "../tests/unit/automation_host.rs"]
mod tests;
