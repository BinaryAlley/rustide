//! Tests for ways in which an agent could get at the Immediate window in spite of its limits: places that it may not use, what is switched off while an answer
//! is awaited, the line that a person types in, the commands of the Edit menu and of completion, and the clipboard (specs/debugger/immediate.md, IMMEDIATE-020
//! and IMMEDIATE-022 to IMMEDIATE-029), written from the specification by a session that knows no implementation.

use std::fs;

use rustide_automation::RunOutcome;
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentConnections, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{CallStackLimitsShell, tells_of_a_hidden_frame},
    debug_limits_shell::{AGENT, DebugLimitsShell, OUTSIDE_LINE, failure},
    immediate_limits_shell::{
        ANSWER_TO_AGENT, ANSWER_TO_PERSON, BOTH, EVALUATE, MCP, READING, RUNNING, SENT, SHEET, TYPED, begin_as_a_person, begin_for, enter_as_a_person,
        evaluate_as_an_agent, evaluated, give_values, last_line, line, lines, lines_of, run_as_a_person, sheet_shell, switch_everything_on, tells_a_secret,
        type_as_a_person, wait_for_the_answer, what_tells,
    },
    variables_limits_shell::{FRAME_SET, LOCALS, plain, read_over, run_over, text_in},
};

/// What the clipboard holds before an agent does something.
const COPIED_BEFORE: &str = "copied before";

/// Returns the outcome of a command that a connected agent runs, as an error when it is no number of an input.
fn number_in(outcome: Option<&RunOutcome>) -> Result<u64, String> {
    if let Some(RunOutcome::Started { operation }) = outcome { Ok(*operation) } else { Err(format!("{EVALUATE}: {outcome:?}")) }
}

/// Covers IMMEDIATE-024 with DEBUGRUN-117, MCPOPTIONS-054 and MCPOPTIONS-059: the program is paused in a file that an agent may not use, and a person and an
/// agent run something there. With each permission the sheet tells the agent what the program holds when Locals does, and otherwise not, there and after the
/// program has gone on to an open file. No answer, no line and no refusal names the place.
#[test]
fn state_when_the_program_is_paused_in_a_closed_place_should_tell_an_agent_as_much_as_locals() {
    let places = [("work/Pier.cs", 6), ("elsewhere/Zebra.cs", OUTSIDE_LINE), ("work/link/Zebra.cs", OUTSIDE_LINE), ("work/.rt/Vault.cs", 5)];
    for (place, line_number) in places {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        paused.shell.link_outside().expect("the folder can be linked");
        let vault = paused.shell.path("work/.rt");
        fs::create_dir_all(&vault)
            .and_then(|()| fs::write(vault.join("Vault.cs"), "class Vault\n{\n    void Open()\n    {\n        Lift();\n    }\n}\n"))
            .expect("the file can be created");
        paused.shell.fake_adapter.set_variables(FRAME_SET, vec![plain("pears", "12", "int")]);
        give_values(&paused.shell);
        paused.pause_in(vec![paused.frame("Walrus.Dive()", place, line_number)]).expect("the program pauses");
        let tells = |permissions: &[&'static str], state: &str, word: &str| paused.read_as(AGENT, permissions, state).to_string().contains(word);
        let compare = |step: &str| {
            for permissions in [&[][..], &[RUN_PROGRAMS.name], &[READ_PROGRAM_OUTPUT.name]] {
                let of_locals = tells(permissions, LOCALS, "pears");
                let of_sheet = [TYPED, "axolotl", SENT, "pangolin"].map(|word| tells(permissions, SHEET, word));
                assert_eq!(of_sheet, [of_locals; 4], "{place}, {step}, with {permissions:?}: {}", paused.read_as(AGENT, permissions, SHEET));
                assert_eq!(of_locals, permissions == [READ_PROGRAM_OUTPUT.name], "{place}, {step}, with {permissions:?}: Locals");
            }
            let read = paused.read_as(AGENT, &paused.shell.every_permission(), SHEET);
            assert!(!tells_of_a_hidden_frame(&read), "{place}, {step}: {read}");
        };

        // Act
        enter_as_a_person(&paused.shell, TYPED).expect("the person works in the sheet");
        evaluate_as_an_agent(&paused.shell, SENT).expect("the text is run");
        let refused = paused.shell.run_as_an_agent(&[], EVALUATE, &[("text", SENT)]);

        // Assert
        assert!(paused.wait_until(|_| tells(&[READ_PROGRAM_OUTPUT.name], LOCALS, "pears")), "{place}: {}", paused.shell.state(LOCALS));
        compare("where it was run");
        paused.pause_in(vec![paused.frame("Harbor.Main()", "work/Quay.cs", 1)]).expect("the program pauses");
        assert!(paused.wait_until(|_| tells(&[READ_PROGRAM_OUTPUT.name], LOCALS, "pears")), "{place}: {}", paused.shell.state(LOCALS));
        compare("in an open file");
        assert!(!tells_of_a_hidden_frame(&json!(failure(&refused))), "{place}: {}", failure(&refused));
    }
}

/// Covers IMMEDIATE-025 with MCPOPTIONS-041 and MCPOPTIONS-044: the user switches Read Program Output or MCP off while the answer to an agent is awaited. The
/// answer comes into the sheet for the person, and the agent's connection reads nothing of it.
#[test]
fn evaluate_immediate_when_reading_is_switched_off_before_the_answer_should_give_the_agent_nothing() {
    for (page, setting) in [READING, MCP] {
        // Arrange
        let paused = sheet_shell().expect("the program pauses");
        let client = paused.connect();
        switch_everything_on(&paused).expect("the user switches the permissions on");
        paused.shell.fake_adapter.hold_next_value(SENT, ANSWER_TO_AGENT);

        // Act
        let number = number_in(run_over(&paused, &client, EVALUATE, &[("text", SENT)]).as_ref()).expect("the text is run");
        let is_asked = paused.wait_until(|waiting| evaluated(&waiting.program) == [SENT]);
        let switched_off = paused.switch(page, setting, false);
        let has_come = paused.answer_late();
        let reads = [None, Some(0), Some(1), Some(1_000)].map(|count| read_over(&paused, &client, SHEET, count));

        // Assert
        assert_eq!((is_asked, switched_off, has_come), (true, Ok(()), true), "{setting}");
        assert_eq!(lines_of(&lines(&paused.shell), number), [line(SENT, "input", true), line(ANSWER_TO_AGENT, "answer", true)], "{setting}: the person");
        assert!(reads.iter().all(|read| !tells_a_secret(&read.to_string()) && read.get("lines").is_none()), "{setting}: {reads:?}");
        assert_eq!(what_tells(&paused, &[RUN_PROGRAMS.name]), Vec::<String>::new(), "{setting}");
    }
}

/// Covers IMMEDIATE-025 with MCPOPTIONS-041 (what has not started is checked again when its turn comes): an agent runs two lines, and the user switches a
/// permission or MCP off before the first is answered. The first one's answer comes, the second is never run, and the sheet tells the person why.
#[test]
fn evaluate_immediate_when_something_is_switched_off_between_two_lines_should_not_run_the_second() {
    for ((page, setting), name) in [(RUNNING, RUN_PROGRAMS.name), (READING, READ_PROGRAM_OUTPUT.name), (MCP, "")] {
        // Arrange
        let paused = sheet_shell().expect("the program pauses");
        let client = paused.connect();
        switch_everything_on(&paused).expect("the user switches the permissions on");
        paused.shell.fake_adapter.hold_next_value(SENT, ANSWER_TO_AGENT);
        let text = format!("{SENT}\n{TYPED}");

        // Act
        let number = number_in(run_over(&paused, &client, EVALUATE, &[("text", &text)]).as_ref()).expect("the text is run");
        let is_asked = paused.wait_until(|waiting| evaluated(&waiting.program) == [SENT]);
        let switched_off = paused.switch(page, setting, false);
        let has_come = paused.answer_late();
        wait_for_the_answer(&paused.shell).expect("the first line is answered");

        // Assert
        assert_eq!((is_asked, switched_off, has_come), (true, Ok(()), true), "{setting}");
        assert_eq!(evaluated(&paused.program), [SENT], "{setting}");
        let all = lines(&paused.shell);
        assert_eq!(lines_of(&all, number), [line(SENT, "input", true), line(ANSWER_TO_AGENT, "answer", true)], "{setting}");
        let of_second = lines_of(&all, number + 1);
        assert_eq!(of_second.first(), Some(&line(TYPED, "input", true)), "{setting}: {all:?}");
        let is_told = |(sentence, kind, _): &(String, String, Option<bool>)| kind == "message" && !sentence.is_empty() && sentence.contains(name);
        assert!(of_second.len() == 2 && of_second.iter().skip(1).all(is_told), "{setting}: {of_second:?}");
    }
}

/// Covers IMMEDIATE-025: the connection of an agent ends before the first of its two lines is answered. The second is not run, although both permissions are
/// still on.
#[test]
fn evaluate_immediate_when_the_connection_ends_between_two_lines_should_not_run_the_second() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    switch_everything_on(&paused).expect("the user switches the permissions on");
    let connection = AgentConnectionId::new(1);
    paused.shell.context.update(|app| AgentConnections::connect(app, connection));
    paused.shell.fake_adapter.hold_next_value(SENT, ANSWER_TO_AGENT);

    // Act
    let number = begin_for(&paused.shell, CommandOrigin::Agent(Some(connection)), &format!("{SENT}\n{TYPED}")).expect("the text is run");
    let is_asked = paused.wait_until(|waiting| evaluated(&waiting.program) == [SENT]);
    paused.shell.context.update(|app| AgentConnections::end(app, connection));
    let has_come = paused.answer_late();

    // Assert
    assert_eq!((is_asked, has_come, evaluated(&paused.program)), (true, true, vec![SENT.to_owned()]));
    let of_second = lines_of(&lines(&paused.shell), number + 1);
    assert_eq!(of_second.last().map(|(_, kind, _)| kind.as_str()), Some("message"), "{of_second:?}");
}

/// Covers IMMEDIATE-022 (while an answer is awaited): a person has run something that takes long. A text of an agent is refused, asks the debugger nothing and
/// leaves the person's evaluation alone, whose answer comes as always.
#[test]
fn evaluate_immediate_when_a_person_awaits_an_answer_should_leave_it_alone() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    paused.shell.fake_adapter.hold_next_value(TYPED, ANSWER_TO_PERSON);
    begin_as_a_person(&paused.shell, TYPED).expect("the person works in the sheet");
    let before = (paused.shell.state(SHEET), paused.request_count());

    // Act
    let refused = paused.shell.run_as_an_agent(&BOTH, EVALUATE, &[("text", SENT)]);
    let after = (paused.shell.state(SHEET), paused.request_count());
    let has_come = paused.answer_late();

    // Assert
    assert!(!failure(&refused).is_empty() && !tells_a_secret(failure(&refused)), "{refused:?}");
    assert_eq!((after, has_come), (before, true));
    assert!(paused.shell.state(SHEET).to_string().contains("axolotl"), "{}", paused.shell.state(SHEET));
    assert_eq!(evaluated(&paused.program), [TYPED]);
}

/// Covers IMMEDIATE-020 and IMMEDIATE-027: with every permission an agent neither writes into the last line
/// nor runs it, empties it, cuts from it or browses the history in it.
#[test]
fn commands_of_the_last_line_when_an_agent_runs_them_should_be_refused_with_every_permission() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let every_permission = paused.shell.every_permission();
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "pears +")).expect("the person works in the sheet");
    paused.copy_elsewhere(COPIED_BEFORE);
    let before = (paused.shell.state(SHEET), paused.request_count());
    let commands: [(&'static str, &[(&str, &str)]); 7] = [
        ("immediate.set-last-line", &[("text", SENT)]),
        ("immediate.set-last-line", &[("text", "wombatCart.Count\n")]),
        ("immediate.run-last-line", &[]),
        ("immediate.previous-input", &[]),
        ("immediate.next-input", &[]),
        ("immediate.cut", &[]),
        ("immediate.clear-last-line", &[]),
    ];

    for (id, pairs) in commands {
        // Act
        let outcome = paused.shell.run_as_an_agent(&every_permission, id, pairs);

        // Assert
        assert!(!failure(&outcome).is_empty() && !tells_a_secret(failure(&outcome)), "{id}: {outcome:?}");
        assert_eq!((paused.shell.state(SHEET), paused.request_count()), before, "{id}");
        assert_eq!(paused.clipboard(), COPIED_BEFORE, "{id}");
    }
}

/// Covers IMMEDIATE-029 and IMMEDIATE-027 with MCPOPTIONS-055: the person works in the sheet, all of it selected and a line half typed. The commands that act
/// where the person works are no way for an agent around those of the sheet: without a permission none copies, changes or runs anything or tells of the text,
/// and with every permission those of completion and those that change the last line do nothing there.
#[test]
fn edit_and_completion_commands_when_the_person_works_in_the_sheet_should_give_an_agent_nothing() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    run_as_a_person(&paused.shell, "view.immediate", &[]).expect("the window opens");
    window.run_until_parked();
    enter_as_a_person(&paused.shell, TYPED).and_then(|()| type_as_a_person(&paused.shell, "quokkaCart.")).expect("the person works in the sheet");
    run_as_a_person(&paused.shell, "immediate.select-all", &[]).expect("the person selects the text");
    paused.copy_elsewhere(COPIED_BEFORE);
    let texts = |state: &Value| (state.get("lines").cloned(), state.get("lastLine").cloned());
    let before = (texts(&paused.shell.state(SHEET)), paused.request_count());
    let every_permission = paused.shell.every_permission();
    let without = ["edit.copy", "edit.select-all", "edit.cut", "edit.delete", "edit.paste", "edit.undo", "edit.redo", "edit.quick-find", "edit.find-in-files"];
    let with_all = [
        "edit.cut",
        "edit.delete",
        "edit.undo",
        "edit.redo",
        "completion.commit",
        "completion.commit-or-new-line",
        "completion.select-next",
        "completion.close",
    ];
    let runs = without.into_iter().map(|id| (id, &[][..])).chain(with_all.into_iter().map(|id| (id, &every_permission[..])));

    for (id, permissions) in runs {
        // Act
        let outcome = paused.shell.run_as_an_agent(permissions, id, &[]);

        // Assert
        let case = format!("{id} with {} permissions: {outcome:?}", permissions.len());
        assert!(outcome != CommandOutcome::Unknown && !tells_a_secret(failure(&outcome)), "{case}");
        assert_eq!((texts(&paused.shell.state(SHEET)), paused.request_count()), before, "{case}");
        assert_eq!((paused.clipboard().as_str(), what_tells(&paused, &[])), (COPIED_BEFORE, Vec::new()), "{case}");
    }
}

/// Covers IMMEDIATE-020 and IMMEDIATE-029 with MCPOPTIONS-060: the clipboard holds one line, which a paste puts into the last line, or two, which it runs. For
/// an agent neither the command of the sheet nor that of the Edit menu does it, with Read the Clipboard alone and with every permission. For a person it does.
#[test]
fn paste_when_an_agent_runs_it_in_the_sheet_should_change_and_run_nothing() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    run_as_a_person(&paused.shell, "view.immediate", &[]).expect("the window opens");
    window.run_until_parked();
    type_as_a_person(&paused.shell, "").expect("the person works in the sheet");
    let before = (paused.shell.state(SHEET), paused.request_count());
    let every_permission = paused.shell.every_permission();

    for copied in [SENT.to_owned(), format!("{SENT}\n{TYPED}\n")] {
        paused.copy_elsewhere(&copied);
        for id in ["immediate.paste", "edit.paste"] {
            for permissions in [&[READ_THE_CLIPBOARD.name][..], &every_permission] {
                // Act
                let outcome = paused.shell.run_as_an_agent(permissions, id, &[]);

                // Assert
                let case = format!("{id} with {} permissions: {outcome:?}", permissions.len());
                assert!(!failure(&outcome).is_empty() && !tells_a_secret(failure(&outcome)), "{case}");
                assert_eq!((paused.shell.state(SHEET), paused.request_count()), before, "{case}");
            }
        }
    }
    run_as_a_person(&paused.shell, "immediate.paste", &[]).and_then(|()| wait_for_the_answer(&paused.shell)).expect("the person pastes");
    let marks: Vec<Option<bool>> = lines(&paused.shell).iter().map(|line| line.get("isFromAgent").and_then(Value::as_bool)).collect();
    assert_eq!((evaluated(&paused.program), marks), (vec![SENT.to_owned(), TYPED.to_owned()], vec![Some(false); 4]));
}

/// Covers IMMEDIATE-027 (completion runs nothing) with VARIABLES-050: a person types the name of a value and a period, behind which its properties are offered.
/// The debugger is asked nothing, also when an agent asks for the state of the sheet meanwhile.
#[test]
fn set_last_line_when_the_text_ends_with_a_period_should_ask_the_debugger_nothing() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    run_as_a_person(&paused.shell, "view.immediate", &[]).expect("the window opens");
    window.run_until_parked();
    let before = paused.request_count();

    for text in ["quokkaCart", "quokkaCart.", "quokkaCart.Count", "quokkaCart.Count."] {
        // Act
        type_as_a_person(&paused.shell, text).expect("the person types");
        let read = paused.part_for_an_agent(&paused.shell.every_permission(), SHEET, None, None);

        // Assert
        assert_eq!((last_line(&paused.shell).as_deref(), text_in(&read, "lastLine"), paused.request_count()), (Some(text), text, before));
    }
}

/// Covers IMMEDIATE-038 with IMMEDIATE-025: an agent runs two lines, and the person takes a step before the first is answered. The program is at another
/// statement then, so the second line is not run there, and the sheet says so.
#[test]
fn evaluate_immediate_when_the_person_steps_between_two_lines_should_not_run_the_second() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    switch_everything_on(&paused).expect("the user switches the permissions on");
    paused.shell.fake_adapter.hold_next_value(SENT, ANSWER_TO_AGENT);
    let number = begin_for(&paused.shell, AGENT, &format!("{SENT}\n{TYPED}")).expect("the text is run");
    let is_asked = paused.wait_until(|waiting| evaluated(&waiting.program) == [SENT]);
    let pause_count = |shell: &DebugLimitsShell| shell.state("debug.session").get("pauseCount").and_then(Value::as_u64);
    let first_pause = pause_count(&paused.shell);

    // Act
    let stepped = run_as_a_person(&paused.shell, "debug.step-over", &[]);
    let has_paused_again = paused.wait_until(|waiting| pause_count(&waiting.shell) > first_pause);
    wait_for_the_answer(&paused.shell).expect("the text is over");

    // Assert
    assert_eq!((is_asked, stepped, has_paused_again), (true, Ok(()), true), "{}", paused.shell.state("debug.session"));
    assert_eq!(evaluated(&paused.program), [SENT], "a line of an earlier pause was run at another statement");
    let of_second = lines_of(&lines(&paused.shell), number + 1);
    assert_eq!(of_second.last().map(|(_, kind, _)| kind.as_str()), Some("message"), "{of_second:?}");
}

/// Covers IMMEDIATE-038 with IMMEDIATE-025: before the second line of an agent the settings file is looked at, which takes a moment while another program
/// writes it. The person takes a step in that moment, and the program is paused again with its calls listed before the file can be read. The second line is not
/// run there, although the agent still may run it.
#[test]
fn evaluate_immediate_when_the_person_steps_while_the_settings_file_is_read_should_not_run_the_second_line() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let folder = tempfile::tempdir().expect("a folder can be made");
    paused.shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
    paused.shell.settle();
    switch_everything_on(&paused).expect("the user switches the permissions on");
    paused.shell.settle();
    let settings = folder.path().join("settings.json");
    let written = fs::read_to_string(&settings).expect("the settings are written");
    paused.shell.fake_adapter.hold_next_value(SENT, ANSWER_TO_AGENT);
    let number = begin_for(&paused.shell, AGENT, &format!("{SENT}\n{TYPED}")).expect("the text is run");
    let pause_count = |shell: &DebugLimitsShell| shell.state("debug.session").get("pauseCount").and_then(Value::as_u64);
    let first_pause = pause_count(&paused.shell);
    fs::write(&settings, "{").expect("the file can be written");
    paused.program.answer_late();
    let is_answered = paused.wait_until(|waiting| lines_of(&lines(&waiting.shell), number).len() == 2);

    // Act
    let stepped = paused.shell.start_for(CommandOrigin::User, &[], "debug.step-over", &[]);
    let has_paused_again = paused.wait_until(|waiting| {
        let is_marked = waiting.shell.state("debug.next-statement").get("isMarked") == Some(&json!(true));
        pause_count(&waiting.shell) > first_pause && is_marked
    });
    let is_still_read = paused.shell.state(SHEET).get("isEvaluating") == Some(&json!(true));
    fs::write(&settings, written).expect("the file can be written");
    wait_for_the_answer(&paused.shell).expect("the text is over");

    // Assert
    assert_eq!((is_answered, stepped, has_paused_again, is_still_read), (true, CommandOutcome::Completed, true, true));
    assert_eq!(evaluated(&paused.program), [SENT], "a line of an earlier pause was run at another statement");
    let of_second = lines_of(&lines(&paused.shell), number + 1);
    let told = of_second.last().map(|(text, kind, _)| (text.contains("run on"), kind.as_str()));
    assert_eq!(told, Some((true, "message")), "{of_second:?}");
}
