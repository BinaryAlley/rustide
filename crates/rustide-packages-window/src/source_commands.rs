//! The commands that change the package sources without the options window, and the state that tells them (OPTNUGET-040 to OPTNUGET-042).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, RegistrationError, StateRegistry};
use rustide_workspace::{MoveDirection, NugetChange, told_address};
use serde_json::{Value, json};

use crate::{packages_permission::NEEDS_CHANGES, source_settings::SourceSettings};

/// The state with the sources.
const SOURCES_STATE: &str = "packages.sources";

/// What the commands tell an agent about what follows.
const RESULT_NOTE: &str = "The files are written in the background: change in the state packages.sources has this number, and tells whether it is still running or why nothing was changed.";

/// What the command that only reads tells an agent.
const READ_NOTE: &str =
    "The files are read in the background: the state packages.sources has the sources once change, which has this number, is not running any more.";

/// Returns an argument of a command.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// The argument that names a source.
const SOURCE: CommandParameter = parameter("source", "The name of the source, as the state packages.sources lists it. It has to be given.");

/// The argument that names a pattern.
const PATTERN: CommandParameter =
    parameter("pattern", "The name of a package, or the beginning of one with a star at its end, such as Contoso.*. It has to be given.");

/// Reads a change out of the arguments of a command.
type ChangeReader = fn(&CommandArguments) -> Result<NugetChange, String>;

/// The commands, each with its label, its input and how the change is read out of it.
const COMMANDS: [(CommandId, &str, &[CommandParameter], ChangeReader); 7] = [
    (
        CommandId::new("packages.add-source"),
        "Add Package Source",
        &[
            parameter("name", "The name of the new source. It has to be given."),
            parameter("address", "The address of its server, or the full path of a folder. It has to be given."),
        ],
        |arguments| Ok(NugetChange::Add { name: given(arguments, "name")?, address: given(arguments, "address")? }),
    ),
    (
        CommandId::new("packages.change-source"),
        "Change Package Source",
        &[
            SOURCE,
            parameter("name", "Its new name. Without it, the name stays."),
            parameter("address", "Its new address, or the full path of a folder. Without it, the address stays."),
        ],
        |arguments| {
            let name = given(arguments, "source")?;
            let new_name = arguments.get("name").unwrap_or(&name).to_owned();
            Ok(NugetChange::Change { new_name, address: arguments.get("address").map(str::to_owned), name })
        },
    ),
    (CommandId::new("packages.remove-source"), "Remove Package Source", &[SOURCE], |arguments| Ok(NugetChange::Remove { name: given(arguments, "source")? })),
    (
        CommandId::new("packages.switch-source"),
        "Switch Package Source On or Off",
        &[SOURCE, parameter("value", "true to switch it on, false to switch it off. It has to be given.")],
        |arguments| {
            let is_enabled = given(arguments, "value")?.parse().map_err(|_| "The value must be true or false.".to_owned())?;
            Ok(NugetChange::Switch { name: given(arguments, "source")?, is_enabled })
        },
    ),
    (CommandId::new("packages.move-source"), "Move Package Source", &[SOURCE, parameter("direction", "up or down. It has to be given.")], |arguments| {
        let direction = match given(arguments, "direction")?.as_str() {
            "up" => MoveDirection::Up,
            "down" => MoveDirection::Down,
            _ => return Err("The direction must be up or down.".to_owned()),
        };
        Ok(NugetChange::Move { name: given(arguments, "source")?, direction })
    }),
    (CommandId::new("packages.map-source"), "Map Packages to Package Source", &[PATTERN, SOURCE], |arguments| {
        Ok(NugetChange::Map { pattern: given(arguments, "pattern")?, sources: vec![given(arguments, "source")?] })
    }),
    (CommandId::new("packages.unmap-pattern"), "Remove Package Source Mapping", &[PATTERN], |arguments| {
        Ok(NugetChange::Unmap { pattern: given(arguments, "pattern")? })
    }),
];

/// Registers the commands and the state.
///
/// # Errors
///
/// Returns that one of them is registered already.
pub(crate) fn register_source_changes(app: &mut App) -> Result<(), RegistrationError> {
    for (id, label, parameters, read) in COMMANDS {
        register(app, Command::new(id, label).with_parameters(parameters), read)?;
    }
    let read = Command::new(CommandId::new("packages.read-sources"), "Read Package Sources").with_result_note(READ_NOTE);
    CommandDispatcher::register_starting(app, read, Rc::new(|_, handler_app| SourceSettings::begin_change(handler_app, None)))?;
    StateRegistry::register(
        app,
        SOURCES_STATE,
        "The package sources in the order of the NuGet configuration files, each with its server or folder, whether it is on and whether it is set for the whole computer, and the patterns of the package source mapping. They are as Rustide has read or written them last; null when it has not yet. change is the last change by a command: its number, whether it is running, and why nothing was changed, if so.",
        Rc::new(read_state),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers `command`, which begins the change that `read` finds in its arguments. A source decides from where code is loaded that the build runs, so an
/// agent needs for it what it needs to change packages.
fn register(app: &mut App, command: Command, read: ChangeReader) -> Result<(), CommandError> {
    let command = command.with_agent_access(NEEDS_CHANGES).with_result_note(RESULT_NOTE);
    CommandDispatcher::register_starting(app, command, Rc::new(move |arguments, handler_app| SourceSettings::begin_change(handler_app, Some(read(arguments)?))))
}

/// Returns the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
fn given(arguments: &CommandArguments, name: &str) -> Result<String, String> {
    arguments.get(name).map(str::to_owned).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns the state. An account in an address, and everything of an address behind its server, is told to nobody.
fn read_state(app: &App) -> Value {
    let Some(settings) = app.try_global::<SourceSettings>() else { return Value::Null };
    let sources = settings.known().map(|files| {
        let source = |source: &rustide_workspace::ConfiguredSource| {
            json!({
                "name": told_address(source.name()),
                "place": told_address(&source.shown_address()),
                "isEnabled": source.is_enabled(),
                "isMachineWide": source.is_machine_wide(),
            })
        };
        files.sources().iter().map(source).collect::<Vec<_>>()
    });
    let mappings = settings.known().map(|files| {
        files
            .mappings()
            .iter()
            .map(|mapping| json!({ "pattern": mapping.pattern, "sources": mapping.sources.iter().map(|name| told_address(name)).collect::<Vec<_>>() }))
            .collect::<Vec<_>>()
    });
    let change = settings.last_change().map(|change| {
        json!({
            "operation": change.operation,
            "isRunning": change.outcome.is_none(),
            "message": change.outcome.as_ref().and_then(|outcome| outcome.as_ref().err()),
        })
    });
    json!({ "sources": sources, "mappings": mappings, "change": change })
}
