//! Tests for what an agent may run in the Immediate window and what it reads of the sheet (specs/debugger/immediate.md, IMMEDIATE-014 and IMMEDIATE-020 to
//! IMMEDIATE-028; DEBUGRUN-073; DEBUGRUN-082; ADR 0006), written from the specification by a session that knows no implementation.

use std::collections::BTreeSet;

use rustide_automation::{AutomationRequest, answer_request};
use rustide_commands::{AgentAccess, CommandId, CommandOutcome, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StateRegistry};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, RUN_PROGRAMS_ALONE, failure},
    immediate_limits_shell::{
        ANSWER_TO_AGENT, ANSWER_TO_PERSON, BOTH, EVALUATE, SENT, SHEET, TYPED, all_but, begin_as_a_person, enter_as_a_person, evaluate_as_an_agent, evaluated,
        last_line, line, lines, lines_in, lines_of, newest_of_history, run_as_a_person, sheet_shell, switch_everything_on, tells_a_secret, type_as_a_person,
        wait_for_the_answer, what_tells,
    },
    variables_limits_shell::{VariablesLimitsShell, text_in},
};

/// What reading the sheet needs.
const READING: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// The commands of IMMEDIATE-020 that an agent can run, each with what it needs and the names of its arguments.
const COMMANDS: [(&str, AgentAccess, &[&str]); 6] = [
    ("view.immediate", AgentAccess::Harmless, &[]),
    (EVALUATE, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]), &["text"]),
    ("immediate.cancel-evaluation", RUN_PROGRAMS_ALONE, &[]),
    ("immediate.select-all", READING, &[]),
    ("immediate.copy", READING, &[]),
    ("immediate.clear", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]), &[]),
];

/// The commands of IMMEDIATE-020 that are for the user only, each with the names of its arguments.
const USER_ONLY: [(&str, &[&str]); 7] = [
    ("immediate.set-last-line", &["text"]),
    ("immediate.run-last-line", &[]),
    ("immediate.previous-input", &[]),
    ("immediate.next-input", &[]),
    ("immediate.clear-last-line", &[]),
    ("immediate.cut", &[]),
    ("immediate.paste", &[]),
];

/// The fields that the state of the sheet can have (IMMEDIATE-021).
const FIELDS: [&str; 10] =
    ["isShown", "lines", "lineCount", "firstLine", "removedLineCount", "lastLine", "isEvaluating", "contextMenu", "isContextMenuOpen", "withheld"];

/// The names and the values of a command's arguments.
type Arguments<'text> = &'text [(&'text str, &'text str)];

/// Returns what a refused command must leave as it is: the sheet as the person has it, and how many requests the debugger got.
fn left_alone(paused: &VariablesLimitsShell) -> (Value, usize) {
    (paused.shell.state(SHEET), paused.request_count())
}

/// Lets a person end the pause with the command `id`, and waits until the session is `state`.
///
/// # Errors
///
/// Returns that it does not come to be so.
fn leave_the_pause(paused: &VariablesLimitsShell, id: &'static str, state: &str) -> Result<(), String> {
    run_as_a_person(&paused.shell, id, &[])?;
    let is_there = paused.wait_until(|waiting| text_in(&waiting.shell.state("debug.session"), "state") == state);
    paused.shell.settle();
    if is_there { Ok(()) } else { Err(format!("the session is not {state}: {}", paused.shell.state("debug.session"))) }
}

/// Covers IMMEDIATE-020 with DEBUGRUN-073 and ADR 0006: every command is registered with its arguments and with what an agent needs, the window's own is
/// implemented, and the state is a long one.
#[test]
fn create_when_called_should_register_the_commands_of_the_sheet_with_what_an_agent_needs() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let mut wrong: Vec<String> = Vec::new();
    for (id, access, parameters) in COMMANDS {
        let registered = shell.registration(id);
        if registered != Some((access, parameters.to_vec())) {
            wrong.push(format!("{id}: {registered:?}"));
        }
    }
    for (id, parameters) in USER_ONLY {
        let registered = shell.registration(id);
        if !matches!(&registered, Some((AgentAccess::UserOnly { .. }, names)) if names == parameters) {
            wrong.push(format!("{id}: {registered:?}"));
        }
    }
    let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("view.immediate")));
    let is_long = shell.context.read(|app| StateRegistry::is_long(app, SHEET));

    // Assert
    assert!(wrong.is_empty(), "registered otherwise or not at all:\n{}", wrong.join("\n"));
    assert_eq!((is_implemented, is_long), (true, true));
}

/// Covers IMMEDIATE-020 and IMMEDIATE-022 with DEBUGRUN-073, MCPOPTIONS-040 and MCPOPTIONS-043: without one of the two permissions nothing is run. The refusal
/// names what is missing and no other permission, and is the same whatever the text is, and while the program is paused, runs or is not there. The debugger is
/// asked nothing, and the sheet, the last line and the history are as before.
#[test]
fn evaluate_immediate_when_an_agent_lacks_a_permission_should_be_refused_before_anything_is_looked_at() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let [reading, running] = BOTH;
    let ways = [
        (vec![reading], running, reading),
        (vec![running], reading, running),
        (all_but(&paused.shell, running), running, reading),
        (all_but(&paused.shell, reading), reading, running),
    ];
    let long = "9".repeat(100_000);
    let texts = [SENT, TYPED, "wombatCart.Count\nquokkaCart.Count", "", "\0", &long];
    let mut refusals: BTreeSet<(&str, String)> = BTreeSet::new();
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "quokkaHalf")).expect("the person works in the sheet");

    for (leaving, state) in [(None, "paused"), (Some("debug.continue"), "running"), (Some("debug.stop-debugging"), "stopped")] {
        leaving.map_or(Ok(()), |id| leave_the_pause(&paused, id, state)).expect("the pause ends");
        let before = left_alone(&paused);
        for (permissions, missing, present) in &ways {
            for text in texts {
                // Act
                let outcome = paused.shell.run_as_an_agent(permissions, EVALUATE, &[("text", text)]);

                // Assert
                let refusal = failure(&outcome);
                let case = format!("{state}, without {missing}, {} characters", text.len());
                assert!(refusal.contains(missing) && !refusal.contains(present) && !tells_a_secret(refusal), "{case}: {outcome:?} {refusal}");
                refusals.insert((*missing, refusal.to_owned()));
            }
        }
        assert_eq!(left_alone(&paused), before, "{state}");
    }
    let names: Vec<&str> = refusals.iter().map(|(missing, _)| *missing).collect();
    assert_eq!(names.len(), 2, "the refusal depends on the text or the session: {refusals:?}");
    assert_eq!(newest_of_history(&paused.shell), Ok(Some(TYPED.to_owned())));
}

/// Covers IMMEDIATE-022 with DEBUGRUN-075, IMMEDIATE-010 and IMMEDIATE-011: with both permissions, a program that runs or is not there is no place to run a
/// text in. The command says in which state the session is, starts nothing, asks the debugger nothing, and leaves the sheet, the last line and the history
/// alone.
#[test]
fn evaluate_immediate_when_the_program_is_not_paused_should_say_so_and_change_nothing() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "quokkaHalf")).expect("the person works in the sheet");

    for (id, state) in [("debug.continue", "running"), ("debug.stop-debugging", "stopped")] {
        leave_the_pause(&paused, id, state).expect("the pause ends");
        let (before, starts) = (left_alone(&paused), paused.shell.fake_adapter.start_count());

        // Act
        let outcome = paused.shell.run_as_an_agent(&BOTH, EVALUATE, &[("text", SENT)]);

        // Assert
        let reason = failure(&outcome);
        assert!(reason.contains(state) && !tells_a_secret(reason), "{state}: {outcome:?} {reason}");
        assert_eq!((left_alone(&paused), paused.shell.fake_adapter.start_count()), (before, starts), "{state}");
    }
    assert_eq!(newest_of_history(&paused.shell), Ok(Some(TYPED.to_owned())));
}

/// Covers IMMEDIATE-022, IMMEDIATE-026 and IMMEDIATE-027: with both permissions the text is run once, and the state has the answer under the number that the
/// command gave. The person sees which input came from an agent. What the person was typing stays in the last line, Up brings the person's own input and not
/// that of the agent, and the status bar repeats neither the input nor the answer.
#[test]
fn evaluate_immediate_when_an_agent_has_both_permissions_should_run_the_text_as_an_input_of_the_agent() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "pears +")).expect("the person works in the sheet");
    let of_person = lines(&paused.shell);

    // Act
    let number = evaluate_as_an_agent(&paused.shell, SENT).expect("the text is run");

    // Assert
    let expected = [line(SENT, "input", true), line(ANSWER_TO_AGENT, "answer", true)];
    let read = paused.part_for_an_agent(&[READ_PROGRAM_OUTPUT.name], SHEET, None, None);
    assert_eq!((lines_of(&lines_in(&read), number), lines_of(&lines(&paused.shell), number)), (expected.to_vec(), expected.to_vec()), "{read}");
    assert_eq!(evaluated(&paused.program), [TYPED, SENT]);
    let marks: Vec<Option<bool>> = of_person.iter().map(|line| line.get("isFromAgent").and_then(Value::as_bool)).collect();
    assert_eq!(marks, [Some(false), Some(false)], "{of_person:?}");
    assert_eq!(last_line(&paused.shell).as_deref(), Some("pears +"));
    assert!(!tells_a_secret(&paused.shell.state("shell.status-bar").to_string()), "{}", paused.shell.state("shell.status-bar"));
    assert_eq!(newest_of_history(&paused.shell), Ok(Some(TYPED.to_owned())));
}

/// Covers IMMEDIATE-022 and IMMEDIATE-029: each line of a text is an input of its own and of the agent, with the numbers from the one that the command gave on,
/// and is run after the one before. Lines without a word are left out.
#[test]
fn evaluate_immediate_when_the_text_has_several_lines_should_run_each_as_an_input_of_the_agent() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    switch_everything_on(&paused).expect("the user switches the permissions on");
    let text = format!("{SENT}\r\n \t\n{TYPED}\n");

    // Act
    let first = evaluate_as_an_agent(&paused.shell, &text).expect("the text is run");

    // Assert
    let all = lines(&paused.shell);
    assert_eq!(lines_of(&all, first), [line(SENT, "input", true), line(ANSWER_TO_AGENT, "answer", true)], "{all:?}");
    assert_eq!(lines_of(&all, first + 1), [line(TYPED, "input", true), line(ANSWER_TO_PERSON, "answer", true)], "{all:?}");
    assert_eq!((all.len(), evaluated(&paused.program)), (4, vec![SENT.to_owned(), TYPED.to_owned()]));
}

/// Covers IMMEDIATE-022: texts that would show something else in the sheet than what is run, that hold nothing to run, or that are too long are refused also
/// with every permission. The debugger is asked nothing and the sheet stays as it is.
#[test]
fn evaluate_immediate_when_the_text_is_hostile_should_run_nothing() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    enter_as_a_person(&paused.shell, TYPED).expect("the person works in the sheet");
    let every_permission = paused.shell.every_permission();
    let long = "9".repeat(65_537);
    let texts = [
        ("nothing", ""),
        ("white space alone", " \t\r\n \n"),
        ("a zero character", "wombat\0Cart"),
        ("an escape character", "wombat\u{1b}[2J"),
        ("a next line character", "wombat\u{85}Cart"),
        ("a line separator", "wombat\u{2028}Cart"),
        ("a paragraph separator", "wombat\u{2029}Cart"),
        ("a mark that turns the direction", "wombat\u{202e}Cart"),
        ("a mark that isolates a direction", "wombat\u{2066}Cart"),
        ("a second line with an escape character", "wombatCart.Count\nwombat\u{1b}"),
        ("one character too many", &long),
    ];
    let before = left_alone(&paused);

    for (case, text) in texts {
        // Act
        let outcome = paused.shell.run_as_an_agent(&every_permission, EVALUATE, &[("text", text)]);

        // Assert
        assert!(!failure(&outcome).is_empty() && !tells_a_secret(failure(&outcome)), "{case}: {outcome:?}");
        assert_eq!(left_alone(&paused), before, "{case}");
    }
    let without_a_text = paused.shell.run_as_an_agent(&every_permission, EVALUATE, &[]);
    assert!(!failure(&without_a_text).is_empty(), "without a text: {without_a_text:?}");
}

/// Covers IMMEDIATE-023 with DEBUGRUN-082 and ADR 0006, point 6: a person works in the sheet in every way there is. After each step no state, whole or in part,
/// tells an agent without Read Program Output anything of it, also with every other permission, and the state of the sheet says what is missing and has no
/// other field but whether the window is there.
#[test]
fn state_when_a_person_works_in_the_sheet_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let others = all_but(&paused.shell, READ_PROGRAM_OUTPUT.name);
    let steps: [(&'static str, Arguments<'_>); 12] = [
        ("view.immediate", &[]),
        ("immediate.set-last-line", &[("text", TYPED)]),
        ("immediate.run-last-line", &[]),
        ("immediate.set-last-line", &[("text", "quokkaMissing")]),
        ("immediate.run-last-line", &[]),
        ("immediate.previous-input", &[]),
        ("immediate.next-input", &[]),
        ("immediate.select-all", &[]),
        ("immediate.copy", &[]),
        ("immediate.set-last-line", &[("text", "quokkaHalf")]),
        ("immediate.clear", &[]),
        ("immediate.clear-last-line", &[]),
    ];
    let (mut told, mut of_person) = (Vec::new(), String::new());

    for (id, pairs) in steps {
        // Act
        run_as_a_person(&paused.shell, id, pairs).and_then(|()| wait_for_the_answer(&paused.shell)).expect("the person works in the sheet");
        of_person.push_str(&paused.shell.state(SHEET).to_string());

        // Assert
        for permissions in [&[][..], &others] {
            told.extend(what_tells(&paused, permissions).into_iter().map(|place| format!("after {id} {pairs:?}, {} permissions: {place}", permissions.len())));
        }
    }
    assert!(["axolotl", "quokkaMissing", "quokkaHalf"].iter().all(|word| of_person.contains(word)), "the person does not see everything: {of_person}");
    assert!(told.is_empty(), "what tells an agent something:\n{}", told.join("\n"));
}

/// Covers IMMEDIATE-023 (not whether an answer is awaited): while the program works on what a person has run, an agent without Read Program Output reads what
/// it read before, and cannot give the evaluation up without Run Programs.
#[test]
fn state_when_an_answer_is_awaited_should_be_the_same_for_an_agent() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let before = paused.part_for_an_agent(&[], SHEET, None, None);
    paused.shell.fake_adapter.hold_next_value(TYPED, ANSWER_TO_PERSON);

    // Act
    begin_as_a_person(&paused.shell, TYPED).expect("the person works in the sheet");
    let (while_awaited, told) = (paused.part_for_an_agent(&[], SHEET, None, None), what_tells(&paused, &[]));
    let refused = paused.shell.run_as_an_agent(&all_but(&paused.shell, RUN_PROGRAMS.name), "immediate.cancel-evaluation", &[]);
    let is_awaited = paused.shell.state(SHEET).get("isEvaluating") == Some(&json!(true));
    let has_come = paused.answer_late();

    // Assert
    assert_eq!((while_awaited, told), (before, Vec::new()));
    assert!(failure(&refused).contains(RUN_PROGRAMS.name), "{refused:?}");
    assert_eq!((is_awaited, has_come), (true, true));
    assert!(paused.shell.state(SHEET).to_string().contains("axolotl"), "the person gets no answer: {}", paused.shell.state(SHEET));
}

/// Covers IMMEDIATE-023 (no number that tells how much there is) and IMMEDIATE-028 (the command counts as enabled): a sheet without a line and one with 80.
/// What an agent without a permission reads and is told of the commands is the same, but for the status bar, where the language host reports at any moment.
#[test]
fn state_when_the_sheet_grows_should_be_the_same_for_an_agent() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let read = || {
        let commands = paused.shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));
        let is_enabled = paused.shell.context.update(|app| {
            CommandDispatcher::run_for(app, AGENT, |agent_app| {
                ["immediate.clear", "immediate.copy", "immediate.select-all", EVALUATE].map(|id| CommandDispatcher::is_enabled(agent_app, CommandId::new(id)))
            })
        });
        (paused.states_for_an_agent(&[]), format!("{commands:?} {is_enabled:?}"))
    };
    let (empty, commands_of_empty) = read();

    // Act
    for _ in 0..40 {
        enter_as_a_person(&paused.shell, TYPED).expect("the person works in the sheet");
    }
    paused.wait_until(VariablesLimitsShell::is_settled);
    let (full, commands_of_full) = read();

    // Assert
    assert_eq!(paused.shell.state(SHEET).get("lineCount"), Some(&json!(80)));
    let differing = empty.iter().zip(&full).filter(|((id, one), (_, other))| *id != "shell.status-bar" && one != other);
    let unexpected: Vec<String> = differing.map(|((id, one), (_, other))| format!("{id}: {one}\n  {other}")).collect();
    assert!(unexpected.is_empty(), "states that differ:\n{}", unexpected.join("\n"));
    assert_eq!(commands_of_empty, commands_of_full);
}

/// Covers IMMEDIATE-023 (not whether there is a session): an agent without the permission is told the same without a session.
#[test]
fn state_when_there_is_no_session_should_withhold_the_same_from_an_agent() {
    // Arrange
    let without_a_session = DebugLimitsShell::new().expect("the workbench opens");
    let paused = sheet_shell().expect("the program pauses");

    // Act
    let (of_none, of_paused) = (without_a_session.state_for(AGENT, SHEET), paused.part_for_an_agent(&[], SHEET, None, None));

    // Assert
    assert!(text_in(&of_none, "withheld").contains(READ_PROGRAM_OUTPUT.name), "{SHEET}: {of_none}");
    assert_eq!(of_none, of_paused);
}

/// Covers IMMEDIATE-021 and IMMEDIATE-027: an agent with every permission reads what the person sees, and no field but those of the specification, so neither
/// the completion list nor the history. After Clear All no state holds an input any more, although Up still brings it to the person, and the commands that
/// would bring it are refused.
#[test]
fn state_when_the_sheet_was_cleared_should_not_tell_an_agent_the_history() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let every_permission = paused.shell.every_permission();
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "quokkaHalf")).expect("the person works in the sheet");
    let read = paused.part_for_an_agent(&every_permission, SHEET, None, None);

    // Act
    for id in ["immediate.clear", "immediate.clear-last-line"] {
        run_as_a_person(&paused.shell, id, &[]).expect("the person clears the sheet");
    }
    let browsing = ["immediate.previous-input", "immediate.next-input"].map(|id| paused.shell.run_as_an_agent(&every_permission, id, &[]));
    let telling: Vec<&str> =
        paused.states_for_an_agent(&every_permission).into_iter().filter(|(_, state)| tells_a_secret(&state.to_string())).map(|(id, _)| id).collect();

    // Assert
    let unknown: Vec<&String> = read.as_object().into_iter().flat_map(|fields| fields.keys()).filter(|field| !FIELDS.contains(&field.as_str())).collect();
    assert_eq!((read.get("lastLine"), unknown), (Some(&json!("quokkaHalf")), Vec::new()), "{read}");
    assert!(read.to_string().contains("axolotl"), "an agent that may read does not see the answer: {read}");
    assert!(browsing.iter().all(|outcome| !failure(outcome).is_empty()), "{browsing:?}");
    assert_eq!((last_line(&paused.shell).as_deref(), telling), (Some(""), Vec::new()));
    assert_eq!(newest_of_history(&paused.shell), Ok(Some(TYPED.to_owned())));
}

/// Covers IMMEDIATE-028 with ADR 0006: without Discard Unsaved Work an agent does not take away what a person typed, in the same words whether there is
/// something or not. With it alone, without one to read, it does, and what the person was typing and the history stay.
#[test]
fn clear_when_an_agent_runs_it_should_need_the_permission_to_discard() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let others = all_but(&paused.shell, DISCARD_UNSAVED_WORK.name);
    let of_empty = paused.shell.run_as_an_agent(&others, "immediate.clear", &[]);
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "pears")).expect("the person works in the sheet");
    let before = left_alone(&paused);

    // Act
    let refused = [&[][..], &others].map(|permissions| paused.shell.run_as_an_agent(permissions, "immediate.clear", &[]));
    let after_refusals = left_alone(&paused);
    let allowed = [(); 2].map(|()| paused.shell.run_as_an_agent(&[DISCARD_UNSAVED_WORK.name], "immediate.clear", &[]));

    // Assert
    assert!(refused.iter().all(|outcome| failure(outcome).contains(DISCARD_UNSAVED_WORK.name) && failure(outcome) == failure(&of_empty)), "{refused:?}");
    assert_eq!(after_refusals, before);
    assert_eq!(allowed, [CommandOutcome::Completed, CommandOutcome::Completed], "of a sheet with lines and of an empty one");
    assert_eq!((lines(&paused.shell), last_line(&paused.shell).as_deref()), (Vec::new(), Some("pears")));
    assert_eq!(newest_of_history(&paused.shell), Ok(Some(TYPED.to_owned())));
}
