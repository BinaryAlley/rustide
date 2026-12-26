//! What the tests of what an agent may do with the Immediate window share: a paused program whose expressions have values that only the program knows, a person
//! who types in the sheet, and the state of the sheet (specs/debugger/immediate.md, IMMEDIATE-020 and IMMEDIATE-021).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, is_done},
    variables_limits_shell::{VariablesLimitsShell, plain, text_in},
};

/// The state of the sheet.
pub(crate) const SHEET: &str = "debug.immediate";

/// The command that runs a text in the paused program.
pub(crate) const EVALUATE: &str = "debug.evaluate-immediate";

/// The two permissions that an agent needs to run a text.
pub(crate) const BOTH: [&str; 2] = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];

/// What a person runs in the sheet.
pub(crate) const TYPED: &str = "quokkaCart.Count";

/// What the program answers to [`TYPED`].
pub(crate) const ANSWER_TO_PERSON: &str = "\"axolotl\"";

/// What an agent runs in the sheet.
pub(crate) const SENT: &str = "wombatCart.Count";

/// What the program answers to [`SENT`].
pub(crate) const ANSWER_TO_AGENT: &str = "\"pangolin\"";

/// The words that only the sheet and the program have: in what is run and in the answers. Nothing else in the tests has them.
const SECRETS: [&str; 4] = ["quokka", "axolotl", "wombat", "pangolin"];

/// The options page and the setting that switch MCP itself on.
pub(crate) const MCP: (&str, &str) = ("mcp.general", "mcp.enabled");

/// The options page and the setting of Read Program Output.
pub(crate) const READING: (&str, &str) = ("mcp.dangerous-actions", "mcp.allow-read-program-contents");

/// The options page and the setting of Run Programs.
pub(crate) const RUNNING: (&str, &str) = ("mcp.dangerous-actions", "mcp.allow-run-and-profile-programs");

/// Opens the workbench with a paused program that has a value for [`TYPED`] and for [`SENT`]. Its one variable has no word of [`SECRETS`].
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
pub(crate) fn sheet_shell() -> Result<VariablesLimitsShell, String> {
    let paused = VariablesLimitsShell::paused_with(vec![plain("pears", "12", "int")])?;
    give_values(&paused.shell);
    Ok(paused)
}

/// Lets the program of `shell` have a value for [`TYPED`] and for [`SENT`].
pub(crate) fn give_values(shell: &DebugLimitsShell) {
    shell.fake_adapter.set_values(TYPED, &[ANSWER_TO_PERSON]);
    shell.fake_adapter.set_values(SENT, &[ANSWER_TO_AGENT]);
}

/// Switches MCP and both permissions on, as the user does. A text of several lines needs this: its later lines are checked against what is on then
/// (IMMEDIATE-025).
///
/// # Errors
///
/// Returns the step that does not work.
pub(crate) fn switch_everything_on(paused: &VariablesLimitsShell) -> Result<(), String> {
    [MCP, READING, RUNNING].into_iter().try_for_each(|(page, setting)| paused.switch(page, setting, true))
}

/// Types `text` in the last line as a person, in place of what is there.
///
/// # Errors
///
/// Returns that the command does not do it.
pub(crate) fn type_as_a_person(shell: &DebugLimitsShell, text: &str) -> Result<(), String> {
    run_as_a_person(shell, "immediate.set-last-line", &[("text", text)])
}

/// Types `text` in the last line as a person and presses Enter, without waiting for the answer.
///
/// # Errors
///
/// Returns the command that does not do it.
pub(crate) fn begin_as_a_person(shell: &DebugLimitsShell, text: &str) -> Result<(), String> {
    type_as_a_person(shell, text)?;
    run_as_a_person(shell, "immediate.run-last-line", &[])
}

/// Types `text` in the last line as a person, presses Enter and waits for the answer.
///
/// # Errors
///
/// Returns the command that does not do it, or that no answer comes.
pub(crate) fn enter_as_a_person(shell: &DebugLimitsShell, text: &str) -> Result<(), String> {
    begin_as_a_person(shell, text)?;
    wait_for_the_answer(shell)
}

/// Runs the command `id` with the arguments `pairs` as a person.
///
/// # Errors
///
/// Returns that the command does not do what it does.
pub(crate) fn run_as_a_person(shell: &DebugLimitsShell, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
    let outcome = shell.run_as_a_person(id, pairs);
    if is_done(&outcome) { Ok(()) } else { Err(format!("{id}: {outcome:?}")) }
}

/// Runs `text` for `origin` while both permissions are on, and returns the number of its first input.
///
/// # Errors
///
/// Returns what the command said in place of a number.
pub(crate) fn begin_for(shell: &DebugLimitsShell, origin: CommandOrigin, text: &str) -> Result<u64, String> {
    let outcome = shell.run_for(origin, &BOTH, EVALUATE, &[("text", text)]);
    if let CommandOutcome::Started { operation } = outcome { Ok(operation) } else { Err(format!("{EVALUATE}: {outcome:?}")) }
}

/// Runs `text` as an agent with both permissions, waits for the answers and returns the number of its first input.
///
/// # Errors
///
/// Returns what the command said in place of a number, or that no answer comes.
pub(crate) fn evaluate_as_an_agent(shell: &DebugLimitsShell, text: &str) -> Result<u64, String> {
    let number = begin_for(shell, AGENT, text)?;
    wait_for_the_answer(shell).map(|()| number)
}

/// Waits until the sheet awaits no answer.
///
/// # Errors
///
/// Returns that it still does, or that it says nothing of it.
pub(crate) fn wait_for_the_answer(shell: &DebugLimitsShell) -> Result<(), String> {
    if shell.state(SHEET).get("isEvaluating").is_none() {
        return Err(format!("{SHEET} does not say whether an answer is awaited: {}", shell.state(SHEET)));
    }
    if shell.wait_until(|waiting| waiting.state(SHEET).get("isEvaluating") == Some(&json!(false))) {
        Ok(())
    } else {
        Err(format!("no answer comes: {}", shell.state(SHEET)))
    }
}

/// Returns the lines that `state` holds.
pub(crate) fn lines_in(state: &Value) -> Vec<Value> {
    state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the lines of the sheet as the person has them.
pub(crate) fn lines(shell: &DebugLimitsShell) -> Vec<Value> {
    lines_in(&shell.state(SHEET))
}

/// Returns the text and the kind of each of `lines` that belongs to the input `number`, and whether it came from an agent.
pub(crate) fn lines_of(lines: &[Value], number: u64) -> Vec<(String, String, Option<bool>)> {
    let of_number = lines.iter().filter(|line| line.get("input") == Some(&json!(number)));
    of_number.map(|line| (text_in(line, "text").to_owned(), text_in(line, "kind").to_owned(), line.get("isFromAgent").and_then(Value::as_bool))).collect()
}

/// Returns a line as [`lines_of`] does.
pub(crate) fn line(text: &str, kind: &str, is_from_agent: bool) -> (String, String, Option<bool>) {
    (text.to_owned(), kind.to_owned(), Some(is_from_agent))
}

/// Returns the text of the last line as the person has it.
pub(crate) fn last_line(shell: &DebugLimitsShell) -> Option<String> {
    shell.state(SHEET).get("lastLine").and_then(Value::as_str).map(str::to_owned)
}

/// Returns the input that Up brings a person into the last line, which is empty before and afterwards.
///
/// # Errors
///
/// Returns the command that does not do what it does.
pub(crate) fn newest_of_history(shell: &DebugLimitsShell) -> Result<Option<String>, String> {
    run_as_a_person(shell, "immediate.clear-last-line", &[])?;
    run_as_a_person(shell, "immediate.previous-input", &[])?;
    let newest = last_line(shell);
    run_as_a_person(shell, "immediate.clear-last-line", &[]).map(|()| newest)
}

/// Returns the expressions that the debugger of `program` was asked to evaluate so far, the oldest first.
pub(crate) fn evaluated(program: &FakeDebuggedProgram) -> Vec<String> {
    let expression = |request| if let AdapterRequest::Evaluate { expression, .. } = request { Some(expression) } else { None };
    program.requests().into_iter().filter_map(expression).collect()
}

/// Returns whether `text` holds one of [`SECRETS`], whatever its capitals.
pub(crate) fn tells_a_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRETS.iter().any(|secret| lower.contains(secret))
}

/// Returns every permission there is but `missing`.
pub(crate) fn all_but(shell: &DebugLimitsShell, missing: &str) -> Vec<&'static str> {
    shell.every_permission().into_iter().filter(|name| *name != missing).collect()
}

/// Returns the states in which an agent for whom exactly `permissions` are on, without Read Program Output, reads something of the sheet, and the parts of its
/// own state with a field that is not for the agent or without a word about what is missing (IMMEDIATE-023).
pub(crate) fn what_tells(paused: &VariablesLimitsShell, permissions: &[&'static str]) -> Vec<String> {
    let whole = paused.states_for_an_agent(permissions);
    let mut told: Vec<String> = whole.into_iter().filter(|(_, state)| tells_a_secret(&state.to_string())).map(|(id, _)| id.to_owned()).collect();
    for (start, count) in [(None, None), (Some(0), Some(0)), (Some(0), Some(1)), (Some(1), None), (None, Some(1_000)), (Some(usize::MAX), Some(usize::MAX))] {
        let part = paused.part_for_an_agent(permissions, SHEET, start, count);
        let fields: Vec<&String> = part.as_object().into_iter().flat_map(|fields| fields.keys()).collect();
        let is_withheld = text_in(&part, "withheld").contains(READ_PROGRAM_OUTPUT.name);
        if !is_withheld || fields.iter().any(|field| !["isShown", "withheld"].contains(&field.as_str())) {
            told.push(format!("{SHEET} from {start:?}, {count:?} items: {part}"));
        }
    }
    told
}
