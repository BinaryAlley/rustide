//! The commands that say what the breakpoints of a line do: their conditions, their message, whether they are switched off once hit, and which breakpoint has
//! to be hit before (BREAKPOINT-087).
//!
//! No message repeats an expression or names a file, since everyone who reads the status bar gets it.

use std::{collections::BTreeSet, path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{BreakpointId, BreakpointService, CommandDispatcher, DocumentWell, RUN_PROGRAMS, RegistrationError};
use rustide_workspace::{BreakpointAction, BreakpointExpression, BreakpointMessage, BreakpointSettings, ExpressionKind, HitComparison, HitCondition};

use crate::breakpoint_target::{BreakpointTarget, CHARACTER, FILE, FILE_PARAMETER, LINE, LINE_PARAMETER};

/// Sets or clears the conditions of the breakpoints of a line.
pub(crate) const SET_CONDITIONS: CommandId = CommandId::new("debug.set-breakpoint-conditions");
/// Sets or clears what they write.
pub(crate) const SET_ACTION: CommandId = CommandId::new("debug.set-breakpoint-action");
/// Says whether they are switched off once hit.
pub(crate) const SET_ONCE_HIT: CommandId = CommandId::new("debug.set-breakpoint-once-hit");
/// Says which breakpoint they wait for.
pub(crate) const SET_DEPENDENCY: CommandId = CommandId::new("debug.set-breakpoint-dependency");

/// The argument with the expression.
pub(crate) const EXPRESSION: CommandParameter =
    optional("expression", "An expression of the program that decides whether the breakpoint is hit. Without it there is none.");
/// The argument with what has to be so of the expression.
pub(crate) const WHEN: CommandParameter = optional("when", "When the expression holds: isTrue, which it is without this, or hasChanged.");
/// The argument with how the hits compare with the count.
pub(crate) const HITS: CommandParameter =
    optional("hits", "How the number of hits has to compare with the count: equal, multiple or atLeast. It goes with the count.");
/// The argument with the number of hits.
pub(crate) const COUNT: CommandParameter = optional("count", "The number that the hits are compared with, from 1 on.");
/// The argument with the message.
pub(crate) const MESSAGE: CommandParameter = optional(
    "message",
    "What is written to the output Debug when the program comes to the breakpoint, with expressions in braces and names such as $FUNCTION. Without it nothing is written.",
);
/// The argument with whether the program goes on after the message.
pub(crate) const CONTINUE: CommandParameter = optional("continue", "Whether the program goes on after the message: true, which it is without this, or false.");
/// The argument with whether the breakpoints are switched off once hit.
pub(crate) const ON: CommandParameter = optional("on", "Whether the breakpoint is switched off once it was hit: true, or false, which it is without this.");
/// The argument with the file of the breakpoint that has to be hit before.
pub(crate) const AWAITED_FILE: CommandParameter = CommandParameter {
    name: "awaitedFile",
    description: "The path of the file with the breakpoint that has to be hit before. Without it and its line, the breakpoint waits for none.",
    kind: ParameterKind::Path,
    is_required: false,
};
/// The argument with the line of that breakpoint.
pub(crate) const AWAITED_LINE: CommandParameter = optional("awaitedLine", "The line of the breakpoint that has to be hit before, counted from one.");
/// The argument with the place of that breakpoint in its line.
pub(crate) const AWAITED_CHARACTER: CommandParameter =
    optional("awaitedCharacter", "The character at which that breakpoint begins, counted from one. Without it the first one of the line is meant.");
/// The argument with the place in the line of the breakpoint that is changed.
const CHARACTER_PARAMETER: CommandParameter = optional(
    CHARACTER,
    "The character at which the breakpoint begins, counted from one. Without it the command changes every breakpoint that begins on the line.",
);

/// The parameters of [`SET_CONDITIONS`].
const CONDITION_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER, EXPRESSION, WHEN, HITS, COUNT];
/// The parameters of [`SET_ACTION`].
const ACTION_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER, MESSAGE, CONTINUE];
/// The parameters of [`SET_ONCE_HIT`].
const ONCE_HIT_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER, ON];
/// The parameters of [`SET_DEPENDENCY`].
const DEPENDENCY_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER, AWAITED_FILE, AWAITED_LINE, AWAITED_CHARACTER];

/// What an agent needs to say what makes a breakpoint run code of the program (BREAKPOINT-088).
const RUNS_CODE: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs for the rest, which counts only when the breakpoint runs code already (BREAKPOINT-088).
const CAN_RUN_CODE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Run Programs to change a breakpoint that has an expression or a message." };

/// What an agent is told when a breakpoint that it may not use has to do with what the breakpoint waits for. It names nothing (BREAKPOINT-088).
const WAITS_FOR_HIDDEN: &str = "Only the user can change what this breakpoint waits for.";

/// Changes one part of the settings of a breakpoint.
pub(crate) type SettingsChange = Box<dyn Fn(&mut BreakpointSettings)>;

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
pub(crate) fn read_conditions(arguments: &CommandArguments) -> Result<SettingsChange, String> {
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
pub(crate) fn read_action(arguments: &CommandArguments) -> Result<SettingsChange, String> {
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

/// Returns which breakpoint `arguments` have the others wait for: the first one of the line that they name, or the one at the character.
///
/// # Errors
///
/// Returns that none begins there, that whoever runs the command may not use the file (BREAKPOINT-055), or that only the user can change it.
fn read_dependency(arguments: &CommandArguments, known: &BreakpointCommandContext, app: &App) -> Result<SettingsChange, String> {
    let awaited = match (arguments.get(AWAITED_FILE.name), arguments.get(AWAITED_LINE.name)) {
        (Some(file), Some(line)) => {
            let place = CommandArguments::default().with(FILE, file).with(LINE, line);
            let place = arguments.get(AWAITED_CHARACTER.name).into_iter().fold(place, |place, character| place.with(CHARACTER, character));
            let target = BreakpointTarget::of(&place, &known.documents, app)?;
            let there = target.breakpoints(known.service.read(app));
            Some(there.first().map(|listed| listed.id).ok_or_else(|| target.none_there())?)
        }
        (None, None) if arguments.get(AWAITED_CHARACTER.name).is_none() => None,
        (_, None) | (None, Some(_)) => return Err("The file and the line of the other breakpoint go together: give both or neither.".to_owned()),
    };
    check_waits_are_shown(&BreakpointTarget::of(arguments, &known.documents, app)?, awaited, known.service.read(app))?;
    Ok(Box::new(move |settings| settings.waits_for = awaited))
}

/// Checks that whoever runs the command may use what the breakpoints of `target` wait for now, and every breakpoint of a circle that would come of it if they
/// waited for `awaited` (BREAKPOINT-088). A person may use all of them.
///
/// # Errors
///
/// Returns that only the user can change it.
fn check_waits_are_shown(target: &BreakpointTarget, awaited: Option<BreakpointId>, service: &BreakpointService) -> Result<(), String> {
    let changed = target.breakpoints(service);
    let is_hidden = |id: BreakpointId| service.get(id).is_some_and(|listed| !service.may_use(listed, &target.access));
    let mut is_refused = changed.iter().filter_map(|listed| listed.breakpoint.settings.waits_for).any(is_hidden);
    let (mut next, mut seen, mut has_met_hidden) = (awaited, BTreeSet::new(), false);
    while let Some(id) = next.filter(|id| seen.insert(*id)) {
        if changed.iter().any(|listed| listed.id == id) {
            is_refused |= has_met_hidden;
            break;
        }
        has_met_hidden |= is_hidden(id);
        next = service.get(id).and_then(|listed| listed.breakpoint.settings.waits_for);
    }
    if is_refused { Err(WAITS_FOR_HIDDEN.to_owned()) } else { Ok(()) }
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
    /// Changes the settings of the breakpoints that `arguments` name as `read` finds in them.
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

    /// Returns the permissions that an agent needs to change the breakpoints that `arguments` name in something that runs no code by itself: one of
    /// them that has an expression or a message does, whether or not it is on (BREAKPOINT-088). `awaited_file` is the file of the breakpoint that they are to
    /// wait for. A file that the agent may not use needs none here, since the command refuses it, and that comes first.
    fn needs(&self, arguments: &CommandArguments, awaited_file: Option<&str>, app: &App) -> Vec<&'static AgentPermission> {
        let Ok(target) = BreakpointTarget::of(arguments, &self.documents, app) else { return Vec::new() };
        if awaited_file.is_some_and(|file| target.access.check(Path::new(file), None).is_err()) {
            return Vec::new();
        }
        let runs_code = target.breakpoints(self.service.read(app)).iter().any(|listed| listed.breakpoint.settings.runs_code());
        if runs_code { vec![&RUN_PROGRAMS] } else { Vec::new() }
    }
}

/// Registers the commands for what the breakpoints of `service` do. They change every breakpoint of a line, or the one at a character, and without a file and a
/// line act at the caret of the active one of `documents`.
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
        (Command::new(SET_CONDITIONS, "Set Breakpoint Conditions").with_agent_access(RUNS_CODE), CONDITION_PARAMETERS, |arguments, _, _| {
            read_conditions(arguments)
        }),
        (Command::new(SET_ACTION, "Set Breakpoint Message").with_agent_access(RUNS_CODE), ACTION_PARAMETERS, |arguments, _, _| read_action(arguments)),
        (Command::new(SET_ONCE_HIT, "Disable Breakpoint Once Hit").with_agent_access(CAN_RUN_CODE), ONCE_HIT_PARAMETERS, read_once_hit),
        (Command::new(SET_DEPENDENCY, "Set Breakpoint to Wait For").with_agent_access(CAN_RUN_CODE), DEPENDENCY_PARAMETERS, read_dependency),
    ];
    let known = BreakpointCommandContext { service: service.clone(), documents: documents.clone() };
    for (command, parameters, read) in commands {
        let changing = known.clone();
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| changing.change(read, arguments, run_app));
        CommandDispatcher::register(app, command.with_parameters(parameters), Some(handler))?;
    }
    let asked = known.clone();
    CommandDispatcher::set_agent_needs(app, SET_ONCE_HIT, Rc::new(move |arguments, asked_app| Ok(asked.needs(arguments, None, asked_app))));
    let needs = move |arguments: &CommandArguments, asked_app: &App| Ok(known.needs(arguments, arguments.get(AWAITED_FILE.name), asked_app));
    CommandDispatcher::set_agent_needs(app, SET_DEPENDENCY, Rc::new(needs));
    Ok(())
}
