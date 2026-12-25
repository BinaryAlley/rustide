//! What the tests of what an agent learns of an exception share: exceptions that hold words which only the program knows, and a program that throws them in the
//! workbench of the tests of the Call Stack.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    READ_PROGRAM_OUTPUT, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::CallStackLimitsShell,
    debug_limits_shell::{AGENT, holds_number},
};

/// The state of the window at an exception.
pub(crate) const EXCEPTION: &str = "debug.exception";

/// The words that only the program knows: in the type and the message of its exception, in its module, in its stack trace, in the inner exception, and in what
/// the debugger says of the pause. Nothing else in the tests has them.
pub(crate) const SECRETS: [&str; 5] = ["numbat", "echidna", "quoll", "bilby", "dunnart"];

/// How often the message of [`long_exception`] repeats its words, a number that no state holds for another reason.
pub(crate) const REPEAT_COUNT: usize = 1_733;

/// The words that the message of [`long_exception`] repeats.
pub(crate) const REPEATED: &str = "a numbat ate it; ";

/// Every command of the window (DEBUGRUN-127), with arguments that it takes.
pub(crate) const COMMANDS: [(&str, &[(&str, &str)]); 10] = [
    ("exception-window.show", &[]),
    ("exception-window.toggle-pin", &[]),
    ("exception-window.toggle-settings", &[]),
    ("exception-window.set-size", &[("width", "640"), ("height", "320")]),
    ("exception-window.show-part", &[("part", "2")]),
    ("exception-window.copy-details", &[]),
    ("exception-window.view-details", &[]),
    ("exception-window.toggle-break-when-thrown", &[]),
    ("exception-window.toggle-module", &[]),
    ("exception-window.close", &[]),
];

/// The commands with a mark in DEBUGRUN-127, which need Read Program Output.
pub(crate) const MARKED: [&str; 5] = [
    "exception-window.show-part",
    "exception-window.copy-details",
    "exception-window.view-details",
    "exception-window.toggle-settings",
    "exception-window.toggle-break-when-thrown",
];

/// Returns an exception as a debugger tells it, at which it paused because of `break_mode`, with the text `message` and the stack trace `stack_trace`. Its
/// type, its module and its inner exception hold [`SECRETS`].
pub(crate) fn thrown(break_mode: &str, message: &str, stack_trace: &str) -> Value {
    json!({
        "breakMode": break_mode, "description": "The numbat is gone", "exceptionId": "CLR/Burrow.NumbatException",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "**Burrow.NumbatException**", "fullTypeName": "Burrow.NumbatException", "message": message,
            "source": "Echidna", "stackTrace": stack_trace, "typeName": "NumbatException",
            "innerException": [{
                "evaluateName": "$exception.InnerException", "formattedDescription": "", "fullTypeName": "Burrow.BilbyException", "message": "no bilby",
                "source": "Echidna", "stackTrace": "   at Burrow.Quoll.Wake()", "typeName": "BilbyException"
            }]
        },
    })
}

/// Returns an exception whose text takes several parts of the window.
pub(crate) fn long_exception(break_mode: &str) -> Value {
    thrown(break_mode, &REPEATED.repeat(REPEAT_COUNT), "   at Burrow.Quoll.Dig()")
}

/// Lets the program of `paused` pause at `exception` where it is, and waits until the person is told of it.
///
/// # Errors
///
/// Returns that the person is not.
pub(crate) fn throw(paused: &CallStackLimitsShell, exception: Value) -> Result<(), String> {
    paused.shell.fake_adapter.set_exception(exception);
    pause_at_an_exception(paused)
}

/// Lets the program of `paused` pause at the exception that its debugger tells or refuses to tell, and waits until the person is told of it.
///
/// # Errors
///
/// Returns that the person is not.
pub(crate) fn pause_at_an_exception(paused: &CallStackLimitsShell) -> Result<(), String> {
    let before = paused.pause_count();
    paused.program.pause_saying("exception", "Exception thrown: 'Burrow.NumbatException' in Dunnart.dll");
    let is_told = paused.wait_until(|waiting| waiting.pause_count() > before && waiting.shell.state(EXCEPTION).get("heading").is_some());
    paused.shell.settle();
    if is_told { Ok(()) } else { Err(format!("the exception is not told: {}", paused.shell.state(EXCEPTION))) }
}

/// Opens the workbench with the program paused at `exception` in the statement `Nail();` of the solution's folder.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
pub(crate) fn throwing_shell(exception: Value) -> Result<CallStackLimitsShell, String> {
    let paused = CallStackLimitsShell::new()?;
    throw(&paused, exception)?;
    Ok(paused)
}

/// Returns every permission there is but `missing`.
pub(crate) fn all_but(paused: &CallStackLimitsShell, missing: &str) -> Vec<&'static str> {
    paused.shell.every_permission().into_iter().filter(|name| *name != missing).collect()
}

/// Returns whether `text` holds one of [`SECRETS`], whatever its capitals.
pub(crate) fn tells_a_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRETS.iter().any(|secret| lower.contains(secret))
}

/// Returns the fields of the state of the window in `state` that an agent without Read Program Output may not have, in their order.
pub(crate) fn fields_too_many(state: &Value) -> Vec<String> {
    let open = ["isWindowOpen", "isPinned", "size", "withheld"];
    state.as_object().into_iter().flat_map(|fields| fields.keys()).filter(|field| !open.contains(&field.as_str())).cloned().collect()
}

/// Returns the states in which an agent for whom exactly `permissions` are on, without Read Program Output, reads something of the exception: one of
/// [`SECRETS`], how long its text is, or a field of the window that is not for it.
pub(crate) fn what_tells(paused: &CallStackLimitsShell, permissions: &[&'static str]) -> Vec<String> {
    let person = paused.shell.state(EXCEPTION);
    let part_count = person.get("partCount").and_then(Value::as_u64).unwrap_or_default();
    let mut told = Vec::new();
    for (id, state) in paused.states_for_an_agent(permissions) {
        let is_length_told = id == EXCEPTION && part_count > 1 && holds_number(&state, part_count);
        let is_window_told = id == EXCEPTION && !fields_too_many(&state).is_empty();
        if tells_a_secret(&state.to_string()) || is_length_told || is_window_told {
            told.push(format!("{id} with {} permissions: {}", permissions.len(), beginning_of(&state.to_string())));
        }
    }
    let withheld = paused.read_as(AGENT, permissions, EXCEPTION);
    if !withheld.get("withheld").and_then(Value::as_str).is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)) {
        told.push(format!("{EXCEPTION} does not say what is missing: {withheld}"));
    }
    told
}

/// Returns the first characters of `text` for a message.
pub(crate) fn beginning_of(text: &str) -> String {
    text.chars().take(400).collect()
}

/// Ends the session of `paused` that a person started, and switches MCP and Run Programs on, as the user does in the options window, so that they stay on when
/// the program starts, which is after the command (MCPOPTIONS-066).
///
/// # Errors
///
/// Returns that the session does not end.
pub(crate) fn stop_and_allow_agents(paused: &CallStackLimitsShell) -> Result<(), String> {
    let stopping = paused.shell.run_as_a_person("debug.stop-debugging", &[]);
    if !paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("stopped"))) {
        return Err(format!("the session does not end: {stopping:?}"));
    }
    paused.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
    });
    Ok(())
}

/// Ends the session of `paused` that a person started, and lets an agent without folders of its own start the program again.
///
/// # Errors
///
/// Returns what did not happen.
pub(crate) fn restart_as_an_agent(mut paused: CallStackLimitsShell) -> Result<CallStackLimitsShell, String> {
    stop_and_allow_agents(&paused)?;
    let starts = paused.shell.fake_adapter.start_count();
    let starting = paused.shell.run_as_an_agent(&[RUN_PROGRAMS.name], "debug.start", &[]);
    if !matches!(starting, CommandOutcome::Started { .. }) || !paused.wait_until(|waiting| waiting.shell.fake_adapter.start_count() > starts) {
        return Err(format!("the agent starts nothing: {starting:?}"));
    }
    paused.program = paused.shell.fake_adapter.next_program().ok_or("the debugger that was started has no program")?;
    let runs = paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("running")));
    if runs { Ok(paused) } else { Err("the program does not run".to_owned()) }
}
