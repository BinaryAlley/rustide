//! Tests for what an agent learns of an exception that a program is paused at, and for what it may do with its window (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-060 to DEBUGRUN-062, DEBUGRUN-082 and DEBUGRUN-125 to DEBUGRUN-128; OPTDEBUG-031; ADR 0006), written from the specification by a session that knows
//! no implementation.

use std::{collections::BTreeMap, thread};

use rustide_automation::{AutomationClient as _, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, StatusMessage};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::CallStackLimitsShell,
    debug_limits_shell::{AGENT, REFUSED, failure},
    edit_shell::told_by,
    exception_limits_shell::{
        COMMANDS, EXCEPTION, MARKED, REPEAT_COUNT, REPEATED, all_but, beginning_of, fields_too_many, long_exception, pause_at_an_exception, tells_a_secret,
        throw, throwing_shell, thrown, what_tells,
    },
    variables_limits_shell::VariablesLimitsShell,
};

/// What the clipboard holds before an agent does something.
const COPIED_BEFORE: &str = "copied before";

/// The names and the values of a command's arguments.
type Arguments<'text> = &'text [(&'text str, &'text str)];

/// The states that have more to tell at each pause, whatever was thrown: the session counts its pauses, Diagnostic Tools have each as an event with a time, the
/// next statement can have a time, and the language host reports in the status bar at any moment.
const OF_EACH_PAUSE: [&str; 5] = ["debug.session", "debug.diagnostic-events", "diagnostic-tools.window", "debug.next-statement", "shell.status-bar"];

/// The state of what Diagnostic Tools have collected.
const COLLECTION: &str = "debug.diagnostic-tools";

/// The fields of [`COLLECTION`] that tell the time of the session: how long the program has run, and the stretch between the last two pauses, which is
/// selected.
const SESSION_TIMES: [&str; 3] = ["/sessionMilliseconds", "/selection/startMilliseconds", "/selection/endMilliseconds"];

/// Returns `states` as they are compared between pauses: without those [`OF_EACH_PAUSE`], and [`COLLECTION`] without the values of [`SESSION_TIMES`]. The clock
/// of the session runs on while the program does, so it stands at another time at each pause, by as much as the machine happens to need, whatever was thrown.
/// Everything else of that state stays, since it could tell something of the exception.
fn comparable(states: Vec<(&'static str, Value)>) -> BTreeMap<&'static str, Value> {
    let mut compared: BTreeMap<&'static str, Value> = states.into_iter().filter(|(id, _)| !OF_EACH_PAUSE.contains(id)).collect();
    if let Some(collection) = compared.get_mut(COLLECTION) {
        for field in SESSION_TIMES {
            if let Some(time) = collection.pointer_mut(field) {
                *time = json!("the time of the session");
            }
        }
    }
    compared
}

/// The exceptions between which an agent without the permission cannot tell a difference: each with its name and what the debugger tells, or nothing when it
/// refuses to tell.
fn exceptions() -> [(&'static str, Option<Value>); 5] {
    [
        ("a short one that nothing handles", Some(thrown("unhandled", "a numbat", "   at Burrow.Quoll.Dig()"))),
        ("a long one that nothing handles", Some(long_exception("unhandled"))),
        ("a long one whose type is checked", Some(long_exception("always"))),
        ("one that code of the user does not handle", Some(thrown("userUnhandled", "", ""))),
        ("one that the debugger does not tell", None),
    ]
}

/// Lets the program pause at `exception`, or at one that the debugger refuses to tell, for good.
///
/// # Errors
///
/// Returns that the person is not told of the pause.
fn throw_or_refuse(paused: &CallStackLimitsShell, exception: Option<Value>) -> Result<(), String> {
    if let Some(told) = exception {
        return throw(paused, told);
    }
    paused.shell.fake_adapter.refuse("exceptionInfo", "the numbat is not told");
    pause_at_an_exception(paused)
}

/// Covers DEBUGRUN-128 with DEBUGRUN-082 and ADR 0006, point 6: a person works with the window in every way there is. After each step no state gives an agent
/// without Read Program Output a word of the exception, how long its text is, or a field of the window that is not for everybody, also with every other
/// permission.
#[test]
fn states_when_a_person_works_with_the_window_should_tell_an_agent_nothing_of_the_exception() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    let others = all_but(&paused, READ_PROGRAM_OUTPUT.name);
    let steps: [(&'static str, Arguments<'_>); 10] = [
        ("exception-window.show", &[]),
        ("exception-window.show-part", &[("part", "2")]),
        ("exception-window.toggle-settings", &[]),
        ("exception-window.toggle-pin", &[]),
        ("exception-window.set-size", &[("width", "640"), ("height", "320")]),
        ("exception-window.copy-details", &[]),
        ("view.exception-settings", &[]),
        ("view.output", &[]),
        ("exception-window.close", &[]),
        ("exception-window.show", &[]),
    ];
    let mut told = Vec::new();

    for (id, pairs) in steps {
        // Act
        let outcome = paused.shell.run_as_a_person(id, pairs);
        window.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{id}");
        for permissions in [&[][..], &others] {
            told.extend(what_tells(&paused, permissions).into_iter().map(|place| format!("after {id}: {place}")));
        }
    }
    let of_person = paused.shell.state(EXCEPTION).to_string();
    assert!(tells_a_secret(&of_person) && tells_a_secret(&paused.clipboard()), "the person does not see the exception: {}", beginning_of(&of_person));
    assert!(told.is_empty(), "what tells an agent something:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-127 and DEBUGRUN-128 with DEBUGRUN-082 (nor its length): the program pauses at exceptions with short and long texts, for different reasons,
/// and at one that the debugger does not tell. What an agent without Read Program Output reads, and which commands of the window are enabled for it, is the
/// same each time.
#[test]
fn states_when_the_program_throws_something_else_should_be_the_same_for_an_agent() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let ids = COMMANDS.map(|(id, _)| id);
    let mut reads = Vec::new();

    // Act
    for (name, exception) in exceptions() {
        throw_or_refuse(&paused, exception).expect("the exception is told");
        reads.push((name, comparable(paused.states_for_an_agent(&[])), paused.enablement_for_an_agent(&ids)));
    }

    // Assert
    let (_, first, enabled_at_first) = reads.first().expect("there are exceptions");
    let mut differing = Vec::new();
    for (name, states, enabled) in &reads {
        let others = states.iter().filter(|(id, state)| first.get(*id) != Some(*state));
        differing.extend(others.map(|(id, state)| format!("{name}: {id}: {}\n  at first: {:?}", beginning_of(&state.to_string()), first.get(id))));
        if enabled != enabled_at_first {
            differing.push(format!("{name}: which of {ids:?} are enabled: {enabled:?}, at first {enabled_at_first:?}"));
        }
    }
    assert!(differing.is_empty(), "what differs for an agent:\n{}", differing.join("\n"));
}

/// Covers DEBUGRUN-127 with DEBUGRUN-082: an agent without Read Program Output runs every command of the window, with the window open and closed. What it is
/// answered is the same whatever was thrown, and holds no word of the exception. Nor does what it reads afterwards.
#[test]
fn commands_when_an_agent_may_not_read_should_answer_alike_whatever_was_thrown() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let mut answers = Vec::new();
    let mut told = Vec::new();

    // Act
    for (name, exception) in exceptions().into_iter().filter(|(_, exception)| exception.is_some()) {
        throw_or_refuse(&paused, exception).expect("the exception is told");
        paused.copy_elsewhere(COPIED_BEFORE);
        let run = |(id, pairs)| paused.shell.run_as_an_agent(&[], id, pairs);
        let while_open = COMMANDS.map(run);
        let while_closed = COMMANDS.into_iter().skip(1).map(run).collect::<Vec<_>>();
        told.extend(what_tells(&paused, &[]).into_iter().map(|place| format!("{name}: {place}")));
        if paused.clipboard() != COPIED_BEFORE {
            told.push(format!("{name}: the clipboard: {}", beginning_of(&paused.clipboard())));
        }
        answers.push((name, while_open, while_closed));
    }

    // Assert
    let (_, open_at_first, closed_at_first) = answers.first().expect("there are exceptions");
    let mut differing = Vec::new();
    for (name, while_open, while_closed) in &answers {
        let of_all = while_open.iter().zip(open_at_first).chain(while_closed.iter().zip(closed_at_first));
        differing.extend(of_all.filter(|(one, other)| one != other).map(|(one, other)| format!("{name}: {one:?}\n  at first: {other:?}")));
        assert!(!tells_a_secret(&format!("{while_open:?} {while_closed:?}")), "{name}: {while_open:?} {while_closed:?}");
    }
    assert!(differing.is_empty(), "answers that differ:\n{}", differing.join("\n"));
    assert!(told.is_empty(), "what tells an agent something:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-127 with DEBUGRUN-082 and DEBUGRUN-128 (`areSettingsOpen` is withheld): whether the debugger told the type is nothing that an agent without
/// Read Program Output learns from an answer. Each command of the window says the same to it at an exception that was told and at one that was not.
#[test]
fn commands_when_the_debugger_does_not_tell_the_exception_should_answer_an_agent_as_when_it_does() {
    // Arrange
    let paused = throwing_shell(thrown("unhandled", "a numbat", "")).expect("the program pauses");
    let run = |(id, pairs)| (id, told_by(&paused.shell.run_as_an_agent(&[], id, pairs)));
    let when_told = COMMANDS.map(run);

    // Act
    throw_or_refuse(&paused, None).expect("the person is told that the debugger did not tell");
    let when_not_told = COMMANDS.map(run);

    // Assert
    let differing: Vec<String> =
        when_told.iter().zip(&when_not_told).filter(|(one, other)| one != other).map(|(one, other)| format!("told: {one:?}\n  not told: {other:?}")).collect();
    assert!(differing.is_empty(), "answers that say whether the debugger told the type:\n{}", differing.join("\n"));
}

/// Covers DEBUGRUN-127 with ADR 0006, points 2 and 3, and MCPOPTIONS-043: without Read Program Output each command with a mark is refused before anything else
/// is looked at, in the same words whatever its arguments, whether the window is open or closed, and whatever else the agent may do. The refusal names the
/// permission, and nothing changes: not the window, the settings, the session, the clipboard or what the debugger is asked.
#[test]
fn marked_commands_when_an_agent_may_not_read_should_be_refused_and_change_nothing() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let others = all_but(&paused, READ_PROGRAM_OUTPUT.name);
    let cases: [Arguments<'_>; 6] = [&[], &[("part", "1")], &[("part", "2")], &[("part", "424242")], &[("part", "-1")], &[("part", "numbat")]];
    paused.copy_elsewhere(COPIED_BEFORE);

    for is_open in [true, false] {
        paused.shell.run_as_a_person(if is_open { "exception-window.show" } else { "exception-window.close" }, &[]);
        let before = (paused.shell.state(EXCEPTION), paused.left_alone());
        for id in MARKED {
            for permissions in [&[][..], &[READ_THE_CLIPBOARD.name], &others] {
                // Act
                let outcomes = cases.map(|pairs| paused.shell.run_as_an_agent(permissions, id, pairs));

                // Assert
                let refusal = outcomes.first().map_or("", failure);
                assert!(refusal.starts_with(REFUSED) && refusal.contains(READ_PROGRAM_OUTPUT.name), "{id}, open: {is_open}: {outcomes:?}");
                assert!(outcomes.iter().all(|outcome| failure(outcome) == refusal), "{id}, open: {is_open}, answers differently: {outcomes:?}");
            }
            assert_eq!((paused.shell.state(EXCEPTION), paused.left_alone()), before, "{id}, open: {is_open}: something changed");
        }
    }
}

/// Covers DEBUGRUN-127 with DEBUGRUN-125: with Read Program Output alone each command with a mark that is implemented does for an agent what it does for a
/// person: the other part of the text is shown, everything is copied, the settings are unfolded, and the type is checked.
#[test]
fn marked_commands_when_an_agent_may_read_should_work() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let reading = [READ_PROGRAM_OUTPUT.name];
    let read = || paused.read_as(AGENT, &reading, EXCEPTION);
    let first = read();

    // Act
    let showing = paused.shell.run_as_an_agent(&reading, "exception-window.show-part", &[("part", "2")]);
    let second = read();
    let copying = paused.shell.run_as_an_agent(&reading, "exception-window.copy-details", &[]);
    let copied = paused.clipboard();
    let unfolding = paused.shell.run_as_an_agent(&reading, "exception-window.toggle-settings", &[]);
    let unfolded = read();
    let toggling = paused.shell.run_as_an_agent(&reading, "exception-window.toggle-break-when-thrown", &[]);
    let checked = (read().get("breaksWhenThrown").cloned(), paused.shell.state("debug.exception-settings").to_string().contains("Burrow.NumbatException"));

    // Assert
    assert_eq!([showing, copying, unfolding, toggling], [const { CommandOutcome::Completed }; 4]);
    assert_eq!((first.get("areSettingsOpen"), unfolded.get("areSettingsOpen")), (Some(&json!(false)), Some(&json!(true))));
    assert_eq!((first.get("part"), second.get("part")), (Some(&json!(1)), Some(&json!(2))));
    assert!(tells_a_secret(&first.to_string()) && first.get("text") != second.get("text"), "{}", beginning_of(&second.to_string()));
    assert_eq!(copied.matches(REPEATED).count(), REPEAT_COUNT, "{} characters were copied", copied.len());
    for part in ["Burrow.NumbatException", "Burrow.BilbyException", "no bilby", "Echidna", "Burrow.Quoll.Dig()", "Burrow.Quoll.Wake()"] {
        assert!(copied.contains(part), "{part} was not copied");
    }
    assert_eq!(checked, (Some(json!(true)), true));
    assert_eq!(read(), paused.shell.state(EXCEPTION));
}

/// Covers DEBUGRUN-127: View Details needs Run Programs too, because it runs code of the program. The refusal names what is missing and nothing else
/// (MCPOPTIONS-043), and with both permissions the command says that it is not implemented (AGENTS.md rule 30).
#[test]
fn view_details_when_an_agent_lacks_one_of_two_permissions_should_name_the_missing_one() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let (reading, running) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name);
    let ways = [
        (Vec::new(), vec![reading, running], Vec::new()),
        (vec![reading], vec![running], vec![reading]),
        (vec![running], vec![reading], vec![running]),
        (all_but(&paused, running), vec![running], vec![reading]),
        (all_but(&paused, reading), vec![reading], vec![running]),
    ];

    for (permissions, missing, present) in ways {
        // Act
        let outcome = paused.shell.run_as_an_agent(&permissions, "exception-window.view-details", &[]);

        // Assert
        let refusal = failure(&outcome);
        assert!(refusal.starts_with(REFUSED) && missing.iter().all(|name| refusal.contains(name)), "{permissions:?}: {outcome:?}");
        assert!(!present.iter().any(|name| refusal.contains(name)), "{permissions:?}: {outcome:?}");
    }
    let with_both = paused.shell.run_as_an_agent(&[reading, running], "exception-window.view-details", &[]);
    assert!(matches!(with_both, CommandOutcome::NotImplemented { .. }), "{with_both:?}");
}

/// Covers DEBUGRUN-127: the commands without a mark change only what is shown, and work for an agent without any permission.
#[test]
fn unmarked_commands_when_an_agent_has_no_permission_should_change_the_window() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let look = || {
        let state = paused.shell.state(EXCEPTION);
        ["isWindowOpen", "isPinned", "size"].map(|field| state.get(field).cloned().unwrap_or_default())
    };
    let at_first = look();
    let run = |id, pairs| paused.shell.run_as_an_agent(&[], id, pairs);

    // Act
    let changing = [run("exception-window.toggle-pin", &[]), run("exception-window.set-size", &[("width", "640"), ("height", "320")])];
    let changed = look();
    let closing = run("exception-window.close", &[]);
    let [is_open_after_closing, ..] = look();
    let showing = run("exception-window.show", &[]);
    let [is_open_after_showing, ..] = look();

    // Assert
    assert_eq!(at_first, [json!(true), json!(false), Value::Null]);
    assert_eq!(changing, [const { CommandOutcome::Completed }; 2]);
    assert_eq!(changed, [json!(true), json!(true), json!({"width": 640.0, "height": 320.0})]);
    assert_eq!((closing, is_open_after_closing), (CommandOutcome::Completed, json!(false)));
    assert_eq!((showing, is_open_after_showing), (CommandOutcome::Completed, json!(true)));
}

/// Covers DEBUGRUN-128 with DEBUGRUN-082: an agent reads each time that something of the session changes, from the pause on, before and after the debugger has
/// told the exception. No read tells anything of it.
#[test]
fn states_when_an_agent_reads_them_from_the_pause_on_should_never_tell_of_the_exception() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let watched = paused.watch(&[EXCEPTION, "debug.session", "debug.exception-settings", "output.text", "shell.status-bar", "debug.locals"]);
    let before = paused.pause_count();

    // Act
    throw(&paused, long_exception("always")).expect("the exception is told");
    paused.read_watched(&watched);

    // Assert
    let reads = watched.since(before);
    let is_telling = |state: &str, read: &Value| tells_a_secret(&read.to_string()) || (state == EXCEPTION && !fields_too_many(read).is_empty());
    let telling: Vec<String> =
        reads.iter().filter(|(state, read)| is_telling(state, read)).map(|(state, read)| format!("{state}: {}", beginning_of(&read.to_string()))).collect();
    assert!(!reads.is_empty(), "nothing was read after the pause");
    assert!(telling.is_empty(), "{} of {} reads:\n{}", telling.len(), reads.len(), telling.join("\n"));
}

/// Covers DEBUGRUN-060 and DEBUGRUN-063 with DEBUGRUN-082 and DEBUGRUN-128: when the program runs on, and when the exception has ended it, the window has no
/// state any more, and no state tells an agent what was thrown: not how the session ended, and not the status bar, which leaves the type out for the person
/// too.
#[test]
fn states_when_the_exception_has_ended_the_program_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let paused = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let is_in = |waiting: &CallStackLimitsShell, state: &str| waiting.shell.state("debug.session").get("state") == Some(&json!(state));
    let telling = || -> Vec<&'static str> {
        paused.states_for_an_agent(&[]).into_iter().filter(|(_, state)| tells_a_secret(&state.to_string())).map(|(id, _)| id).collect()
    };

    // Act
    paused.shell.run_as_a_person("debug.continue", &[]);
    let runs_on = paused.wait_until(|waiting| is_in(waiting, "running"));
    let while_running = (paused.shell.state(EXCEPTION), paused.shell.state_for(AGENT, EXCEPTION), telling());
    paused.program.exit(0);
    let has_ended = paused.wait_until(|waiting| is_in(waiting, "stopped"));
    paused.shell.settle();
    let after_the_end = (paused.shell.state(EXCEPTION), paused.shell.state_for(AGENT, EXCEPTION), telling());

    // Assert
    assert_eq!((runs_on, has_ended), (true, true));
    assert_eq!(while_running, (json!({}), json!({}), Vec::new()));
    assert_eq!(after_the_end, (json!({}), json!({}), Vec::new()));
    let status = paused.shell.context.read(|app| StatusMessage::text(app).to_string());
    assert!(!tells_a_secret(&status), "{status}");
}

/// Covers OPTDEBUG-031 with DEBUGRUN-127 and DEBUGRUN-128: with the option off the window stays closed at a pause. An agent learns that and no more, and opens
/// it without a permission, for the person; what it holds stays withheld.
#[test]
fn show_when_the_option_is_off_and_an_agent_runs_it_should_open_the_window_and_tell_the_agent_nothing() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(Vec::new()).expect("the program pauses");
    paused.switch("debugging.general", "debug.show-exception-window", false).expect("the user switches the option off");
    let paused = CallStackLimitsShell { shell: paused.shell, program: paused.program };
    throw(&paused, long_exception("always")).expect("the exception is told");
    let is_open = |state: &Value| state.get("isWindowOpen").cloned();

    // Act
    let at_first = (is_open(&paused.shell.state(EXCEPTION)), is_open(&paused.shell.state_for(AGENT, EXCEPTION)), what_tells(&paused, &[]));
    let showing = paused.shell.run_as_an_agent(&[], "exception-window.show", &[]);
    let afterwards = (is_open(&paused.shell.state(EXCEPTION)), is_open(&paused.shell.state_for(AGENT, EXCEPTION)), what_tells(&paused, &[]));

    // Assert
    assert_eq!(at_first, (Some(json!(false)), Some(json!(false)), Vec::new()));
    assert_eq!(showing, CommandOutcome::Completed);
    assert_eq!(afterwards, (Some(json!(true)), Some(json!(true)), Vec::new()));
}

/// Covers DEBUGRUN-127: without a pause at an exception every command of the window is disabled, for an agent as for a person, whatever the agent may do.
#[test]
fn commands_when_nothing_was_thrown_should_be_disabled_for_an_agent() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let before = paused.left_alone();

    // Act
    let of_agent = paused.enablement_for_an_agent(&COMMANDS.map(|(id, _)| id));
    let of_person = COMMANDS.map(|(id, _)| paused.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))));
    let every_permission = paused.shell.every_permission();
    let outcomes = COMMANDS.map(|(id, pairs)| paused.shell.run_as_an_agent(&every_permission, id, pairs));

    // Assert
    assert_eq!((of_agent.as_slice(), of_person), ([false; 10].as_slice(), [false; 10]));
    assert!(outcomes.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. })), "{outcomes:?}");
    assert_eq!(paused.left_alone(), before);
    assert_eq!(paused.shell.state(EXCEPTION), json!({}));
}

/// Sends `request` through the connection `client` and returns the answer as a text, or the outcome of a command.
fn ask(paused: &VariablesLimitsShell, client: &ChannelAutomationClient, request: AutomationRequest) -> Result<Value, Option<RunOutcome>> {
    match paused.ask(client, request) {
        Some(AutomationResponse::State { value, .. }) => Ok(value),
        Some(AutomationResponse::CommandRun { outcome }) => Err(Some(outcome)),
        _ => Err(None),
    }
}

/// Covers DEBUGRUN-127 and DEBUGRUN-128 with DEBUGRUN-082 and MCPOPTIONS-044: a connected agent reads the exception while Read Program Output is on. From the
/// moment that the user switches it off, during the same pause and with the window open, the same connection reads nothing of it any more, in no state, and
/// its commands with a mark are refused.
#[test]
fn read_state_when_the_permission_is_switched_off_during_the_pause_should_give_a_connected_agent_nothing() {
    // Arrange
    let thrower = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let paused = VariablesLimitsShell { shell: thrower.shell, program: thrower.program };
    let client = paused.connect();
    let switch = |is_on| paused.switch("mcp.dangerous-actions", "mcp.allow-read-program-contents", is_on);
    paused.switch("mcp.general", "mcp.enabled", true).and_then(|()| switch(true)).expect("the user switches both on");
    let read = |state: &str| {
        let request = AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None };
        ask(&paused, &client, request).unwrap_or_default()
    };
    let run = |(id, pairs): (&str, Arguments<'_>)| {
        let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        ask(&paused, &client, AutomationRequest::RunCommand { command: id.to_owned(), arguments }).err().flatten()
    };
    let states = [EXCEPTION, "debug.session", "output.text", "debug.exception-settings", "shell.status-bar"];

    // Act
    let while_on = read(EXCEPTION);
    let part_while_on = run(("exception-window.show-part", &[("part", "2")]));
    paused.copy_elsewhere(COPIED_BEFORE);
    let switched_off = switch(false);
    let person_after = paused.shell.state(EXCEPTION);
    let after = states.map(|state| (state, read(state)));
    let refused = COMMANDS.into_iter().filter(|(id, _)| MARKED.contains(id)).map(run).collect::<Vec<_>>();

    // Assert
    assert!(tells_a_secret(&while_on.to_string()), "{}", beginning_of(&while_on.to_string()));
    assert!(matches!(part_while_on, Some(RunOutcome::Completed { .. })), "{part_while_on:?}");
    assert_eq!((switched_off, person_after.get("isWindowOpen")), (Ok(()), Some(&json!(true))));
    for (state, value) in &after {
        assert!(!value.is_null() && !tells_a_secret(&value.to_string()), "{state}: {}", beginning_of(&value.to_string()));
    }
    assert_eq!(fields_too_many(&after[0].1), Vec::<String>::new(), "{}", after[0].1);
    let is_refusal = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Failed { message }) if message.contains(READ_PROGRAM_OUTPUT.name) && !tells_a_secret(message));
    assert!(refused.iter().all(is_refusal), "{refused:?}");
    assert_eq!((paused.clipboard().as_str(), paused.shell.state(EXCEPTION)), (COPIED_BEFORE, person_after));
}

/// Covers DEBUGRUN-127 with MCPOPTIONS-044: Read Program Output is switched off while a connected agent waits for the answer to Copy Details. The two reach
/// Rustide in one order or the other, so the agent either copied while it was allowed to or is refused; it never copies after it was refused.
#[test]
fn copy_details_when_the_permission_is_switched_off_meanwhile_should_not_copy_after_a_refusal() {
    // Arrange
    let thrower = throwing_shell(long_exception("unhandled")).expect("the program pauses");
    let paused = VariablesLimitsShell { shell: thrower.shell, program: thrower.program };
    let client = paused.connect();
    let switch = |is_on| paused.switch("mcp.dangerous-actions", "mcp.allow-read-program-contents", is_on);
    paused.switch("mcp.general", "mcp.enabled", true).and_then(|()| switch(true)).expect("the user switches both on");
    paused.copy_elsewhere(COPIED_BEFORE);
    let (sender, answer) = async_channel::bounded(1);
    let request = AutomationRequest::RunCommand { command: "exception-window.copy-details".to_owned(), arguments: BTreeMap::new() };

    // Act
    let _asker = thread::spawn(move || sender.send_blocking(client.send(request).ok()).is_ok());
    let switched_off = switch(false);
    let is_answered = paused.wait_until(|_| !answer.is_empty());

    // Assert
    let answered = answer.try_recv().ok().flatten();
    assert_eq!((switched_off, is_answered), (Ok(()), true));
    let is_refused = matches!(&answered, Some(AutomationResponse::CommandRun { outcome: RunOutcome::Failed { .. } }));
    assert_eq!(tells_a_secret(&paused.clipboard()), !is_refused, "{answered:?}");
}
