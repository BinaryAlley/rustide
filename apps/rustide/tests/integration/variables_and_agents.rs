//! Tests for what an agent learns from Locals and Autos and may do with them (specs/debugger/variables.md, VARIABLES-050 to VARIABLES-052 and VARIABLES-067 to
//! VARIABLES-071; DEBUGRUN-082; ADR 0006), written from the specification by a session that knows no implementation.

use std::collections::BTreeMap;

use rustide_automation::{AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, answer_request};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, failure, holds_number, without_session_times},
    variables_limits_shell::{AUTOS, FRAME_SET, LOCALS, VariablesLimitsShell, plain, rows_in, text_in, with_members},
};

/// The words that only the program knows: in names, values and types of its variables, and of what is inside of them. Nothing else in the tests has them.
const SECRETS: [&str; 4] = ["quokka", "axolotl", "pangolin", "wombat"];

/// How many variables the program has in the tests of their number. No state holds the number for another reason.
const SECRET_COUNT: usize = 617;

/// The commands that act on rows and need the permission to read (VARIABLES-069).
const READING_COMMANDS: [&str; 6] =
    ["variables.select-row", "variables.toggle-row", "variables.select-all", "variables.collapse-parent", "variables.copy", "variables.copy-value"];

/// The fields of the state of a window that an agent without the permission to read may get (VARIABLES-070).
const OPEN_FIELDS: [&str; 7] = ["isShown", "toolbar", "columns", "columnWidths", "areHeadingsDimmed", "isHexadecimal", "withheld"];

/// What the clipboard holds before an agent does something.
const COPIED_BEFORE: &str = "copied before";

/// The names and the values of a command's arguments.
type Arguments<'text> = &'text [(&'text str, &'text str)];

/// Returns the variables of the program: one that Autos lists too, one with something inside, and one with 250 members.
fn secret_variables() -> Vec<Value> {
    vec![plain("Nail", "\"axolotl\"", "Pangolin.Text"), with_members("quokkaCart", "Pangolin.Cart", 2, 2), with_members("quokkaList", "Pangolin.List", 3, 250)]
}

/// Opens the workbench with the program paused with [`secret_variables`].
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn secret_shell() -> Result<VariablesLimitsShell, String> {
    let paused = VariablesLimitsShell::paused_with(secret_variables())?;
    paused.shell.fake_adapter.set_variables(2, vec![plain("wombatCount", "\"axolotl inside\"", "Pangolin.Number"), plain("wombatOwner", "null", "string")]);
    paused.shell.fake_adapter.set_variables(3, (0..250).map(|index| plain(&format!("wombat{index}"), "axolotl", "Pangolin.Item")).collect());
    Ok(paused)
}

/// Returns every permission there is but `missing`.
fn all_but(paused: &VariablesLimitsShell, missing: &str) -> Vec<&'static str> {
    paused.shell.every_permission().into_iter().filter(|name| *name != missing).collect()
}

/// Returns whether `text` holds one of [`SECRETS`], whatever its capitals.
fn tells_a_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRETS.iter().any(|secret| lower.contains(secret))
}

/// Returns whether `value` holds [`SECRET_COUNT`] somewhere, as a number or as a word of a text.
fn tells_the_count(value: &Value) -> bool {
    let wanted = SECRET_COUNT.to_string();
    let is_word = value.to_string().split(|character: char| !character.is_alphanumeric()).any(|word| word == wanted);
    is_word || u64::try_from(SECRET_COUNT).is_ok_and(|count| holds_number(value, count))
}

/// Returns the states, and the parts of the two long ones, in which an agent for whom exactly `permissions` are on reads a secret, and those of the two windows
/// that have a field which is not for it.
fn what_tells(paused: &VariablesLimitsShell, permissions: &[&'static str]) -> Vec<String> {
    let whole = paused.states_for_an_agent(permissions);
    let mut told: Vec<String> = whole.into_iter().filter(|(_, state)| tells_a_secret(&state.to_string())).map(|(id, _)| id.to_owned()).collect();
    let parts = [(None, None), (Some(0), Some(0)), (Some(0), Some(1)), (Some(1), Some(1)), (None, Some(1_000)), (Some(usize::MAX), Some(usize::MAX))];
    for state in [LOCALS, AUTOS] {
        for (start, count) in parts {
            let part = paused.part_for_an_agent(permissions, state, start, count);
            let fields: Vec<&String> = part.as_object().into_iter().flat_map(|fields| fields.keys()).collect();
            let is_withheld = text_in(&part, "withheld").contains(READ_PROGRAM_OUTPUT.name);
            if tells_a_secret(&part.to_string()) || !is_withheld || fields.iter().any(|field| !OPEN_FIELDS.contains(&field.as_str())) {
                told.push(format!("{state} from {start:?}, {count:?} items: {fields:?}"));
            }
        }
    }
    told
}

/// Covers VARIABLES-070 with DEBUGRUN-082 and ADR 0006, point 6: a person works with the variables in every way there is. After each step no state, whole or in
/// part, gives an agent without Read Program Output a name, a value or a type, also with every other permission, and the two windows give it only the fields
/// that are for everybody, and say what is missing.
#[test]
fn states_when_a_person_works_with_the_variables_should_tell_an_agent_nothing_of_them() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let (cart, plain_row) = (paused.id_of("quokkaCart"), paused.id_of("Nail"));
    let others = all_but(&paused, READ_PROGRAM_OUTPUT.name);
    let steps: [(&'static str, Arguments<'_>); 12] = [
        ("view.autos", &[]),
        ("view.locals", &[]),
        ("variables.toggle-row", &[("row", &cart), ("window", "locals")]),
        ("variables.select-row", &[("row", &cart), ("window", "locals")]),
        ("variables.copy", &[]),
        ("variables.select-all", &[("window", "locals")]),
        ("variables.copy-value", &[("window", "locals")]),
        ("variables.toggle-hexadecimal", &[]),
        ("variables.toggle-row", &[("row", &plain_row), ("window", "locals")]),
        ("variables.select-row", &[("row", "no such row"), ("window", "locals")]),
        ("variables.select-all", &[("window", "autos")]),
        ("variables.copy", &[("window", "autos")]),
    ];
    let mut told = Vec::new();

    for (id, pairs) in steps {
        // Act
        let outcome = paused.shell.run_as_a_person(id, pairs);
        paused.wait_until(VariablesLimitsShell::is_settled);

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
        for permissions in [&[][..], &others] {
            told.extend(what_tells(&paused, permissions).into_iter().map(|place| format!("after {id} {pairs:?} with {permissions:?}: {place}")));
        }
    }
    let of_person = paused.shell.state(LOCALS).to_string().to_lowercase();
    assert!(SECRETS.iter().all(|secret| of_person.contains(secret)), "the person does not see everything: {of_person}");
    assert!(tells_a_secret(&paused.shell.state(AUTOS).to_string()) && tells_a_secret(&paused.clipboard()), "{}", paused.told(AUTOS));
    assert!(told.is_empty(), "what tells an agent something:\n{}", told.join("\n"));
}

/// Covers VARIABLES-070 with DEBUGRUN-082 (nor its length): the program has three variables at one pause and 617 others at the next. What an agent without Read
/// Program Output reads and is told of the commands is the same, but for the session, which counts its pauses, Diagnostic Tools, which have each pause as an
/// event with a number and a time, and the status bar, where the language host reports at any moment; none of them tells anything of the variables.
/// The times of the session in what Diagnostic Tools have collected are left out as well, and nothing else of that state.
#[test]
fn states_when_the_program_has_other_variables_should_be_the_same_for_an_agent() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let read = || {
        let commands = paused.shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));
        (without_session_times(paused.states_for_an_agent(&[])), format!("{commands:?}"))
    };
    let (few, commands_of_few) = read();

    // Act
    paused.shell.fake_adapter.set_variables(FRAME_SET, (0..SECRET_COUNT).map(|index| plain(&format!("quokka{index}"), "axolotl", "Pangolin")).collect());
    paused.pause().expect("the program pauses");
    let (many, commands_of_many) = read();

    // Assert
    assert_eq!(paused.shell.state(LOCALS).get("rowCount"), Some(&json!(SECRET_COUNT)), "{}", paused.told(LOCALS));
    let differing = few.iter().zip(&many).filter(|(one, other)| one != other);
    let of_each_pause = ["debug.session", "debug.diagnostic-events", "diagnostic-tools.window", "shell.status-bar"];
    let unexpected: Vec<String> = differing.filter(|((id, _), _)| !of_each_pause.contains(id)).map(|(one, other)| format!("{one:?}\n  {other:?}")).collect();
    assert!(unexpected.is_empty(), "states that differ:\n{}", unexpected.join("\n"));
    let counting: Vec<&str> = many.iter().filter(|(_, state)| tells_the_count(state) || tells_a_secret(&state.to_string())).map(|(id, _)| *id).collect();
    assert_eq!(counting, Vec::<&str>::new(), "states that tell of the variables or how many there are");
    assert_eq!(commands_of_few, commands_of_many);
}

/// Covers VARIABLES-070 (an agent gets `withheld` in place of all of these): it is told so without a session too, so that this says nothing about the program.
#[test]
fn states_when_there_is_no_session_should_withhold_the_same_from_an_agent() {
    // Arrange
    let without_a_session = DebugLimitsShell::new().expect("the workbench opens");
    let paused = secret_shell().expect("the program pauses");

    for state in [LOCALS, AUTOS] {
        // Act
        let of_none = without_a_session.state_for(AGENT, state);
        let of_paused = paused.part_for_an_agent(&[], state, None, None);

        // Assert
        let fields = |value: &Value| value.as_object().map(|all| all.keys().cloned().collect::<Vec<String>>());
        assert_eq!(fields(&of_none), fields(&of_paused), "{state}");
        assert_eq!((of_none.get("withheld"), text_in(&of_none, "withheld").is_empty()), (of_paused.get("withheld"), false), "{state}");
    }
}

/// Covers VARIABLES-069 with ADR 0006, points 2 and 3, and MCPOPTIONS-043: without Read Program Output every command on rows is refused before anything else is
/// looked at, in the same words whether the row exists, has something inside, or is no row at all. The refusal names the permission and tells nothing, the
/// debugger is asked nothing, and rows, selection and clipboard stay as they are.
#[test]
fn commands_when_an_agent_may_not_read_should_be_refused_in_words_that_tell_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let (cart, plain_row) = (paused.id_of("quokkaCart"), paused.id_of("Nail"));
    paused.shell.run_as_a_person("variables.select-row", &[("row", &plain_row), ("window", "locals")]);
    paused.copy_elsewhere(COPIED_BEFORE);
    let cases: [Arguments<'_>; 6] =
        [&[("row", &cart), ("window", "locals")], &[("row", &plain_row)], &[("row", "424242")], &[("row", "../?")], &[("window", "autos")], &[]];
    let others = all_but(&paused, READ_PROGRAM_OUTPUT.name);
    let before = (paused.shell.state(LOCALS), paused.shell.state(AUTOS), paused.request_count());

    for id in READING_COMMANDS {
        for permissions in [&[][..], &[RUN_PROGRAMS.name], &others] {
            // Act
            let outcomes: Vec<CommandOutcome> = cases.iter().map(|pairs| paused.shell.run_as_an_agent(permissions, id, pairs)).collect();

            // Assert
            let refusal = outcomes.first().map_or("", failure);
            assert!(refusal.contains(READ_PROGRAM_OUTPUT.name) && !tells_a_secret(refusal), "{id} with {permissions:?}: {outcomes:?}");
            assert!(outcomes.iter().all(|outcome| failure(outcome) == refusal), "{id} with {permissions:?} answers differently: {outcomes:?}");
        }
    }
    assert_eq!((paused.shell.state(LOCALS), paused.shell.state(AUTOS), paused.request_count()), before);
    assert_eq!(paused.clipboard(), COPIED_BEFORE);
}

/// Covers VARIABLES-050, VARIABLES-069 and VARIABLES-071: opening a row runs code of the program, so it needs both permissions. With one of them, or with all
/// but one, a row is not opened, not closed and gets no further members; the refusal names what is missing and nothing else, and the debugger is asked nothing.
/// With both, the row is opened with one question to the debugger.
#[test]
fn toggle_row_when_an_agent_lacks_one_of_two_permissions_should_ask_the_debugger_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let has_opened = paused.toggle(&paused.id_of("quokkaList"));
    let (cart, list) = (paused.id_of("quokkaCart"), paused.id_of("quokkaList"));
    let more = paused.id_of("100 of 250");
    let (reading, running) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name);
    let (all_but_reading, all_but_running) = (all_but(&paused, reading), all_but(&paused, running));
    let ways = [(vec![reading], running, reading), (vec![running], reading, running), (all_but_running, running, reading), (all_but_reading, reading, running)];
    let before = (paused.shell.state(LOCALS), paused.request_count());

    for (permissions, missing, present) in &ways {
        for row in [&cart, &list, &more] {
            // Act
            let outcome = paused.shell.run_as_an_agent(permissions, "variables.toggle-row", &[("row", row), ("window", "locals")]);

            // Assert
            let refusal = failure(&outcome);
            assert!(refusal.contains(missing) && !refusal.contains(present) && !tells_a_secret(refusal), "{permissions:?}, row {row}: {outcome:?}");
        }
    }
    assert_eq!((has_opened, more.is_empty()), ((CommandOutcome::Completed, true), false), "{}", paused.told(LOCALS));
    assert_eq!((paused.shell.state(LOCALS), paused.request_count()), before);
    let allowed = paused.shell.run_as_an_agent(&[reading, running], "variables.toggle-row", &[("row", &cart), ("window", "locals")]);
    let is_open = paused.wait_until(|waiting| !waiting.row("wombatCount").is_null());
    assert_eq!((allowed, is_open, paused.request_count()), (CommandOutcome::Completed, true, before.1 + 1));
}

/// Covers VARIABLES-069: with both permissions, an agent that makes up what a row is called is refused, and the debugger is asked nothing. No such name leads
/// to a set of variables that the debugger never gave.
#[test]
fn toggle_row_when_an_agent_makes_up_a_row_should_ask_the_debugger_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let permissions = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];
    let long = "9".repeat(100_000);
    let rows = ["", " ", "-1", "424242", "4294967295", "4294967296", "18446744073709551615", "18446744073709551616", "1.5", "quokkaCart", "\0", &long];
    let before = (paused.shell.state(LOCALS), paused.shell.state(AUTOS), paused.request_count());

    for row in rows {
        // Act
        let outcome = paused.shell.run_as_an_agent(&permissions, "variables.toggle-row", &[("row", row), ("window", "locals")]);

        // Assert
        assert!(!failure(&outcome).is_empty(), "row {}: {outcome:?}", row.chars().take(30).collect::<String>());
    }
    assert_eq!((paused.shell.state(LOCALS), paused.shell.state(AUTOS), paused.request_count()), before);
}

/// Covers VARIABLES-067 and VARIABLES-069: Copy and Copy Value change the clipboard for an agent only with Read Program Output, which is enough. Read the
/// Clipboard does not stand in for it, and with every permission no state shows what is on the clipboard (MCPOPTIONS-060).
#[test]
fn copy_when_an_agent_runs_it_should_change_the_clipboard_only_with_the_permission_to_read() {
    for (id, expected) in [("variables.copy", "Nail\t\"axolotl\"\tPangolin.Text"), ("variables.copy-value", "\"axolotl\"")] {
        // Arrange
        let paused = secret_shell().expect("the program pauses");
        paused.shell.run_as_a_person("variables.select-row", &[("row", &paused.id_of("Nail")), ("window", "locals")]);
        paused.copy_elsewhere(COPIED_BEFORE);

        // Act
        let refused = [&[][..], &[RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name]].map(|permissions| paused.shell.run_as_an_agent(permissions, id, &[]));
        let after_refusals = paused.clipboard();
        let allowed = paused.shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], id, &[]);

        // Assert
        assert!(refused.iter().all(|outcome| failure(outcome).contains(READ_PROGRAM_OUTPUT.name)), "{id}: {refused:?}");
        assert_eq!(after_refusals, COPIED_BEFORE, "{id}");
        assert_eq!((allowed, paused.clipboard().trim_end()), (CommandOutcome::Completed, expected), "{id}");
    }
}

/// Covers VARIABLES-069 with DEBUGRUN-082 (Copying): the person works in Locals, whose rows are selected. The commands of the Edit menu, which act where the
/// person works and need no permission, are no way for an agent around the one of Copy: nothing is copied and nothing is selected.
#[test]
fn edit_commands_when_the_person_works_in_locals_should_give_an_agent_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.locals", &[]);
    window.run_until_parked();
    paused.shell.run_as_a_person("variables.select-row", &[("row", &paused.id_of("Nail")), ("window", "locals")]);
    paused.copy_elsewhere(COPIED_BEFORE);
    let before = rows_in(&paused.shell.state(LOCALS));

    for id in ["edit.copy", "edit.cut", "edit.select-all", "edit.copy", "edit.delete", "edit.quick-find", "edit.find-in-files"] {
        // Act
        let outcome = paused.shell.run_as_an_agent(&[], id, &[]);

        // Assert
        assert!(outcome != CommandOutcome::Unknown && !tells_a_secret(&format!("{outcome:?}")), "{id}: {outcome:?}");
        assert_eq!(paused.clipboard(), COPIED_BEFORE, "{id}: {outcome:?}");
        assert_eq!(what_tells(&paused, &[]), Vec::<String>::new(), "{id}");
    }
    assert_eq!(rows_in(&paused.shell.state(LOCALS)), before);
}

/// Reads the state `state` through the connection `client`, with at most `count` rows from the first on, or whole.
fn read_over(paused: &VariablesLimitsShell, client: &ChannelAutomationClient, state: &str, count: Option<usize>) -> Value {
    let answer = paused.ask(client, AutomationRequest::ReadState { state: state.to_owned(), start: count.map(|_| 0), count });
    if let Some(AutomationResponse::State { value, .. }) = answer { value } else { Value::Null }
}

/// Runs the command `id` with the arguments `pairs` through the connection `client`, and returns what it ended with.
fn run_over(paused: &VariablesLimitsShell, client: &ChannelAutomationClient, id: &str, pairs: Arguments<'_>) -> Option<RunOutcome> {
    let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let answer = paused.ask(client, AutomationRequest::RunCommand { command: id.to_owned(), arguments });
    if let Some(AutomationResponse::CommandRun { outcome }) = answer { Some(outcome) } else { None }
}

/// Returns whether `outcome` is a refusal that names the permission to read.
fn is_refused_reading(outcome: Option<&RunOutcome>) -> bool {
    matches!(outcome, Some(RunOutcome::Failed { message }) if message.contains(READ_PROGRAM_OUTPUT.name))
}

/// Covers VARIABLES-070 with DEBUGRUN-082 and MCPOPTIONS-044: an agent whose connection was there before the user switched Read Program Output on reads the
/// variables while it is on. From the moment that the user switches it off, the next read of the same connection gives nothing any more, whole or in part, and
/// its commands are refused, until the user switches it on again.
#[test]
fn read_state_when_the_permission_is_switched_off_between_two_reads_should_give_a_connected_agent_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let client = paused.connect();
    let at_first = read_over(&paused, &client, LOCALS, None);
    let switch = |is_on| paused.switch("mcp.dangerous-actions", "mcp.allow-read-program-contents", is_on);
    paused.switch("mcp.general", "mcp.enabled", true).and_then(|()| switch(true)).expect("the user switches both on");
    let row = paused.id_of("Nail");

    // Act
    let while_on = (read_over(&paused, &client, LOCALS, None), run_over(&paused, &client, "variables.select-row", &[("row", &row), ("window", "locals")]));
    paused.copy_elsewhere(COPIED_BEFORE);
    let switched_off = switch(false);
    let after =
        [(LOCALS, None), (LOCALS, Some(1)), (LOCALS, Some(0)), (AUTOS, None), (AUTOS, Some(1))].map(|(state, count)| read_over(&paused, &client, state, count));
    let refused = ["variables.copy", "variables.copy-value", "variables.select-all"].map(|id| run_over(&paused, &client, id, &[]));
    let harmless = ["variables.toggle-hexadecimal", "view.autos", "view.locals"].map(|id| run_over(&paused, &client, id, &[]));
    let clipboard = paused.clipboard();
    let switched_on = switch(true);
    let on_again = read_over(&paused, &client, LOCALS, None);

    // Assert
    assert!(!at_first.is_null() && !tells_a_secret(&at_first.to_string()), "{at_first}");
    assert!(tells_a_secret(&while_on.0.to_string()) && matches!(while_on.1, Some(RunOutcome::Completed { .. })), "{while_on:?}");
    assert_eq!((switched_off, switched_on), (Ok(()), Ok(())));
    for state in &after {
        assert!(text_in(state, "withheld").contains(READ_PROGRAM_OUTPUT.name) && !tells_a_secret(&state.to_string()), "{state}");
        assert_eq!((state.get("rows"), state.get("rowCount")), (None, None), "{state}");
    }
    assert!(refused.iter().all(|outcome| is_refused_reading(outcome.as_ref())), "{refused:?}");
    assert!(harmless.iter().all(|outcome| matches!(outcome, Some(RunOutcome::Completed { .. }))) && !tells_a_secret(&format!("{harmless:?}")), "{harmless:?}");
    assert_eq!(clipboard, COPIED_BEFORE);
    assert!(tells_a_secret(&on_again.to_string()), "{on_again}");
}

/// Covers VARIABLES-070 and VARIABLES-071 with MCPOPTIONS-044: an agent opens a row while both permissions are on, and the user switches the one to read off
/// before the debugger has answered. What comes then is for the person alone.
#[test]
fn toggle_row_when_the_permission_is_switched_off_before_the_answer_should_give_the_agent_nothing() {
    // Arrange
    let paused = secret_shell().expect("the program pauses");
    let client = paused.connect();
    paused.switch("mcp.general", "mcp.enabled", true).expect("the user switches MCP on");
    for setting in ["mcp.allow-read-program-contents", "mcp.allow-run-and-profile-programs"] {
        paused.switch("mcp.dangerous-actions", setting, true).expect("the user switches the permission on");
    }
    paused.shell.fake_adapter.hold_next_answer(2, json!({"variables": [plain("wombatLate", "axolotl", "Pangolin")]}));

    // Act
    let opened = run_over(&paused, &client, "variables.toggle-row", &[("row", &paused.id_of("quokkaCart")), ("window", "locals")]);
    let is_asked = paused.wait_until(|waiting| waiting.parts_asked(2).len() == 1);
    let switched_off = paused.switch("mcp.dangerous-actions", "mcp.allow-read-program-contents", false);
    paused.program.answer_late();
    let has_come = paused.wait_until(|waiting| !waiting.row("wombatLate").is_null());
    let read = read_over(&paused, &client, LOCALS, Some(1_000));

    // Assert
    assert!(matches!(opened, Some(RunOutcome::Completed { .. })), "{opened:?}");
    assert_eq!((is_asked, switched_off, has_come), (true, Ok(()), true), "{}", paused.told(LOCALS));
    assert!(text_in(&read, "withheld").contains(READ_PROGRAM_OUTPUT.name) && !tells_a_secret(&read.to_string()), "{read}");
    assert_eq!(what_tells(&paused, &[RUN_PROGRAMS.name]), Vec::<String>::new());
}
