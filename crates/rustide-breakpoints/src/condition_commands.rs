//! The commands that say what the breakpoints of a line do: their conditions, their message, whether they are switched off once hit, and which breakpoint has
//! to be hit before (BREAKPOINT-087).
//!
//! No message repeats an expression or names a file, since everyone who reads the status bar gets it.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{BreakpointId, BreakpointService, CommandDispatcher, DocumentWell, RegistrationError};
use rustide_workspace::{BreakpointAction, BreakpointExpression, BreakpointMessage, BreakpointSettings, ExpressionKind, HitComparison, HitCondition};

use crate::breakpoint_target::{BreakpointTarget, FILE, FILE_PARAMETER, LINE, LINE_PARAMETER};

/// Sets or clears the conditions of the breakpoints of a line.
const SET_CONDITIONS: CommandId = CommandId::new("debug.set-breakpoint-conditions");
/// Sets or clears what they write.
const SET_ACTION: CommandId = CommandId::new("debug.set-breakpoint-action");
/// Says whether they are switched off once hit.
const SET_ONCE_HIT: CommandId = CommandId::new("debug.set-breakpoint-once-hit");
/// Says which breakpoint they wait for.
const SET_DEPENDENCY: CommandId = CommandId::new("debug.set-breakpoint-dependency");

/// The argument with the expression.
const EXPRESSION: CommandParameter =
    optional("expression", "An expression of the program that decides whether the breakpoint is hit. Without it there is none.");
/// The argument with what has to be so of the expression.
const WHEN: CommandParameter = optional("when", "When the expression holds: isTrue, which it is without this, or hasChanged.");
/// The argument with how the hits compare with the count.
const HITS: CommandParameter = optional("hits", "How the number of hits has to compare with the count: equal, multiple or atLeast. It goes with the count.");
/// The argument with the number of hits.
const COUNT: CommandParameter = optional("count", "The number that the hits are compared with, from 1 on.");
/// The argument with the message.
const MESSAGE: CommandParameter = optional(
    "message",
    "What is written to the output Debug when the program comes to the breakpoint, with expressions in braces and names such as $FUNCTION. Without it nothing is written.",
);
/// The argument with whether the program goes on after the message.
const CONTINUE: CommandParameter = optional("continue", "Whether the program goes on after the message: true, which it is without this, or false.");
/// The argument with whether the breakpoints are switched off once hit.
const ON: CommandParameter = optional("on", "Whether the breakpoint is switched off once it was hit: true, or false, which it is without this.");
/// The argument with the file of the breakpoint that has to be hit before.
const AWAITED_FILE: CommandParameter = CommandParameter {
    name: "awaitedFile",
    description: "The path of the file with the breakpoint that has to be hit before. Without it and its line, the breakpoint waits for none.",
    kind: ParameterKind::Path,
    is_required: false,
};
/// The argument with the line of that breakpoint.
const AWAITED_LINE: CommandParameter = optional("awaitedLine", "The line of the breakpoint that has to be hit before, counted from one.");

/// The parameters of [`SET_CONDITIONS`].
const CONDITION_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, EXPRESSION, WHEN, HITS, COUNT];
/// The parameters of [`SET_ACTION`].
const ACTION_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, MESSAGE, CONTINUE];
/// The parameters of [`SET_ONCE_HIT`].
const ONCE_HIT_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, ON];
/// The parameters of [`SET_DEPENDENCY`].
const DEPENDENCY_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, AWAITED_FILE, AWAITED_LINE];

/// Agents run none of these commands until the limits of BREAKPOINT-088 have the tests of a Test author (AGENTS.md rule 48).
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can change what a breakpoint does." };

/// Changes one part of the settings of a breakpoint.
type SettingsChange = Box<dyn Fn(&mut BreakpointSettings)>;

/// Returns, for the arguments of a command, how it changes the settings of a breakpoint, or why it cannot.
type ReadChange = fn(&CommandArguments, &BreakpointCommandContext, &App) -> Result<SettingsChange, String>;

/// What the commands work on.
#[derive(Debug, Clone)]
struct BreakpointCommandContext {
    /// The breakpoints.
    service: Entity<BreakpointService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
}

/// Returns a parameter that takes any text and can be left out.
const fn optional(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Returns the conditions that `arguments` set.
///
/// # Errors
///
/// Returns why they make no sense.
fn read_conditions(arguments: &CommandArguments, _: &BreakpointCommandContext, _: &App) -> Result<SettingsChange, String> {
    let expression = match (arguments.get(EXPRESSION.name), arguments.get(WHEN.name)) {
        (Some(text), when) => {
            let kind = when.map_or(Some(ExpressionKind::IsTrue), ExpressionKind::named).ok_or("The expression can hold when it isTrue or hasChanged.")?;
            Some(BreakpointExpression::new(kind, text.to_owned()).map_err(|error| format!("The expression cannot be used. {error}"))?)
        }
        (None, Some(_)) => return Err("It makes no sense to say when an expression holds without an expression.".to_owned()),
        (None, None) => None,
    };
    let hit_condition = match (arguments.get(HITS.name), arguments.get(COUNT.name)) {
        (Some(hits), Some(count)) => {
            let comparison = HitComparison::named(hits).ok_or("The hits can be equal, multiple or atLeast.")?;
            let number = count.parse::<u64>().map_err(|_| "The count has to be a whole number from 1 on.")?;
            Some(HitCondition::new(comparison, number).map_err(|error| error.to_string())?)
        }
        (None, None) => None,
        (Some(_), None) | (None, Some(_)) => return Err("The hits and the count go together: give both or neither.".to_owned()),
    };
    Ok(Box::new(move |settings| {
        settings.expression.clone_from(&expression);
        settings.hit_condition = hit_condition;
    }))
}

/// Returns the message that `arguments` set.
///
/// # Errors
///
/// Returns why it makes no sense.
fn read_action(arguments: &CommandArguments, _: &BreakpointCommandContext, _: &App) -> Result<SettingsChange, String> {
    let should_go_on = is_true(arguments, CONTINUE.name)?;
    let action = match arguments.get(MESSAGE.name) {
        Some(text) => {
            let message = BreakpointMessage::new(text.to_owned()).map_err(|error| format!("The message cannot be used. {error}"))?;
            Some(BreakpointAction { message, should_go_on: should_go_on.unwrap_or(true) })
        }
        None if should_go_on.is_some() => return Err("It makes no sense to say whether the program goes on without a message.".to_owned()),
        None => None,
    };
    Ok(Box::new(move |settings| settings.action.clone_from(&action)))
}

/// Returns whether `arguments` have the breakpoints switched off once hit.
///
/// # Errors
///
/// Returns that they say neither.
fn read_once_hit(arguments: &CommandArguments, _: &BreakpointCommandContext, _: &App) -> Result<SettingsChange, String> {
    let is_on = is_true(arguments, ON.name)?.unwrap_or(false);
    Ok(Box::new(move |settings| settings.is_disabled_once_hit = is_on))
}

/// Returns which breakpoint `arguments` have the others wait for: the first one of the line that they name.
///
/// # Errors
///
/// Returns that none begins there, or that whoever runs the command may not use the file (BREAKPOINT-055).
fn read_dependency(arguments: &CommandArguments, known: &BreakpointCommandContext, app: &App) -> Result<SettingsChange, String> {
    let awaited = match (arguments.get(AWAITED_FILE.name), arguments.get(AWAITED_LINE.name)) {
        (Some(file), Some(line)) => {
            let place = CommandArguments::default().with(FILE, file).with(LINE, line);
            let target = BreakpointTarget::of(&place, &known.documents, app)?;
            let there = target.breakpoints(known.service.read(app));
            Some(there.first().map(|listed| listed.id).ok_or_else(|| target.none_there())?)
        }
        (None, None) => None,
        (Some(_), None) | (None, Some(_)) => return Err("The file and the line of the other breakpoint go together: give both or neither.".to_owned()),
    };
    Ok(Box::new(move |settings| settings.waits_for = awaited))
}

/// Returns whether the argument `name` of `arguments` is true or false; `None` when it is not there.
///
/// # Errors
///
/// Returns that it is neither.
fn is_true(arguments: &CommandArguments, name: &str) -> Result<Option<bool>, String> {
    let read = |text: &str| text.parse::<bool>().map_err(|_| format!("The argument {name} has to be true or false."));
    arguments.get(name).map(read).transpose()
}

impl BreakpointCommandContext {
    /// Changes the settings of the breakpoints on the line that `arguments` name as `read` finds in them.
    ///
    /// # Errors
    ///
    /// Returns why not. Nothing has changed then.
    fn change(&self, read: ReadChange, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let target = BreakpointTarget::of(arguments, &self.documents, app)?;
        let change = read(arguments, self, app)?;
        let there = target.breakpoints(self.service.read(app));
        if there.is_empty() {
            return Err(target.none_there());
        }
        let with_change = |settings: &BreakpointSettings| {
            let mut settings = settings.clone();
            change(&mut settings);
            settings
        };
        let changes: Vec<(BreakpointId, BreakpointSettings)> = there.iter().map(|listed| (listed.id, with_change(&listed.breakpoint.settings))).collect();
        self.service.update(app, |this, context| this.set_settings(changes, context)).map_err(|error| error.to_string())
    }
}

/// Registers the commands for what the breakpoints of `service` do, which without a file and a line act at the caret of the active one of `documents`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_condition_commands(
    app: &mut App,
    service: &Entity<BreakpointService>,
    documents: &Entity<DocumentWell>,
) -> Result<(), RegistrationError> {
    let commands: [(Command, &'static [CommandParameter], ReadChange); 4] = [
        (Command::new(SET_CONDITIONS, "Set Breakpoint Conditions"), CONDITION_PARAMETERS, read_conditions),
        (Command::new(SET_ACTION, "Set Breakpoint Message"), ACTION_PARAMETERS, read_action),
        (Command::new(SET_ONCE_HIT, "Disable Breakpoint Once Hit"), ONCE_HIT_PARAMETERS, read_once_hit),
        (Command::new(SET_DEPENDENCY, "Set Breakpoint to Wait For"), DEPENDENCY_PARAMETERS, read_dependency),
    ];
    for (command, parameters, read) in commands {
        let known = BreakpointCommandContext { service: service.clone(), documents: documents.clone() };
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| known.change(read, arguments, run_app));
        CommandDispatcher::register(app, command.with_parameters(parameters).with_agent_access(USER_ONLY), Some(handler))?;
    }
    Ok(())
}
