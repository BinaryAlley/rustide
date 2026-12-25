//! Behavior tests for closing during a debugging session (specs/debugger/running-and-stepping.md, DEBUGRUN-028; specs/shell/question-dialog.md,
//! QUESTION-060 to QUESTION-064; ADR 0006): File > Close Solution and File > Exit ask first, each with a kind of question of its own, and an agent may
//! answer Stop Debugging only with what ending the session, and what follows from it, need.

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, EXIT_RUSTIDE, ExitProgress, OPEN_SOLUTIONS, RUN_PROGRAMS, exit_progress, exit_rustide};
use serde_json::{Value, json};

use crate::debugging_shell::{CONTINUE, DebuggingShell, START, asked_of_debugger};

/// The command that closes the solution.
const CLOSE_SOLUTION: &str = "file.close-solution";

/// The command that exits Rustide.
const EXIT: &str = "file.exit";

/// The command that answers the open question (QUESTION-061).
const ANSWER_QUESTION: &str = "window.answer-question";

/// The kind of the question before the solution closes during a session (DEBUGRUN-028).
const STOP_BEFORE_CLOSING: &str = "debug.stop-before-closing";

/// The kind of the question before Rustide exits during a session (DEBUGRUN-028).
const STOP_BEFORE_EXIT: &str = "debug.stop-before-exit";

/// An answer as the state `shell.question` tells it: its id, its label, whether it is the default, whether it is the way out, the names of the permissions
/// it needs, and whether an agent may give it now.
type Answer = (String, String, bool, bool, BTreeSet<String>, bool);

/// Returns the state `shell.question`.
fn question(debugging: &DebuggingShell) -> Value {
    debugging.shell.state("shell.question")
}

/// Returns the number of the open question; `None` when none is open.
fn question_number(debugging: &DebuggingShell) -> Option<u64> {
    question(debugging).get("id").and_then(Value::as_u64)
}

/// Returns the answers of `asked`, the state `shell.question`, in their order.
fn answers_of(asked: &Value) -> Vec<Answer> {
    let text = |answer: &Value, name: &str| answer.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let flag = |answer: &Value, name: &str| answer.get(name).and_then(Value::as_bool).unwrap_or_default();
    let told = |answer: &Value| {
        let permissions = answer.get("permissions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        (text(answer, "id"), text(answer, "label"), flag(answer, "isDefault"), flag(answer, "isWayOut"), permissions, flag(answer, "canAgentGive"))
    };
    asked.get("answers").and_then(Value::as_array).into_iter().flatten().map(told).collect()
}

/// Returns the answers of the question before closing during a session, as DEBUGRUN-028 has them while every permission is off: Stop Debugging, the default,
/// which needs the permissions called `stop_needs`, and Cancel, the way out, which needs none.
fn stop_or_cancel(stop_needs: &[&str]) -> Vec<Answer> {
    let needed = stop_needs.iter().map(|name| (*name).to_owned()).collect();
    vec![
        ("stop".to_owned(), "Stop Debugging".to_owned(), true, false, needed, false),
        ("cancel".to_owned(), "Cancel".to_owned(), false, true, BTreeSet::new(), true),
    ]
}

/// Returns the arguments that give the open question the answer `answer`.
fn answer_arguments(debugging: &DebuggingShell, answer: &str) -> CommandArguments {
    let number = question_number(debugging).map_or_else(String::new, |number| number.to_string());
    CommandArguments::default().with("question", number).with("answer", answer)
}

/// Runs the command `id` with `arguments` as an agent does for whom exactly the permissions called `names_on` are on, and lets what it started settle.
fn run_as_agent(debugging: &DebuggingShell, id: &'static str, arguments: &CommandArguments, names_on: &[&'static str]) -> CommandOutcome {
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let outcome = debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run));
    debugging.shell.context.run_until_parked();
    outcome
}

/// Gives the open question the answer `answer` as an agent does for whom exactly the permissions called `names_on` are on.
fn answer_as_agent(debugging: &DebuggingShell, answer: &str, names_on: &[&'static str]) -> CommandOutcome {
    run_as_agent(debugging, ANSWER_QUESTION, &answer_arguments(debugging, answer), names_on)
}

/// Gives the open question the answer `answer` as a person does who clicks its button.
fn answer_as_person(debugging: &DebuggingShell, answer: &str) -> CommandOutcome {
    debugging.shell.run_with(ANSWER_QUESTION, &answer_arguments(debugging, answer))
}

/// Returns whether `outcome` is the refusal of what an agent tried without the permissions called `missing`: it names each of them and says who can turn
/// them on (MCPOPTIONS-043).
fn is_refused_for(outcome: &CommandOutcome, missing: &[&str]) -> bool {
    matches!(outcome, CommandOutcome::Failed { message }
        if message.contains("did not run") && message.contains("Only the user can turn") && missing.iter().all(|name| message.contains(name)))
}

/// Returns whether a solution is open.
fn is_solution_open(debugging: &DebuggingShell) -> bool {
    !debugging.shell.state("workspace.solution").is_null()
}

/// Returns how far Rustide is on its way out.
fn progress(debugging: &DebuggingShell) -> ExitProgress {
    debugging.shell.context.read(exit_progress)
}

/// Returns whether the debugger of `program` is gone: it ended when it was asked to, or the connection to it was closed.
fn is_debugger_gone(program: Option<&FakeDebuggedProgram>) -> bool {
    program.is_some_and(|debugged| debugged.take_over().is_none_or(|mut process| process.wait_until_closed()))
}

/// Returns whether the debugger of `program` was asked to leave the program running when it goes.
fn is_program_left_running(program: Option<&FakeDebuggedProgram>) -> bool {
    asked_of_debugger(program).contains(&AdapterRequest::Disconnect { should_end_program: false })
}

/// Covers DEBUGRUN-028, QUESTION-060 and QUESTION-064: during a session, File > Close Solution and File > Exit do not go on. Each asks, with a question of
/// its own kind whose title is "Rustide" and which names the program. The answers are Stop Debugging, the default, which an agent may give only with Run
/// Programs and with what follows, Open Solutions or Exit Rustide, and Cancel, the way out, which needs nothing. Nothing has been done yet: the session goes
/// on, the debugger was asked nothing, the solution is open and Rustide is not exiting.
#[test]
fn closing_commands_when_there_is_a_session_should_ask_whether_to_stop_debugging_and_do_nothing_yet() {
    // Arrange
    let cases: [(&'static str, &str, &[&str]); 2] =
        [(CLOSE_SOLUTION, STOP_BEFORE_CLOSING, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]), (EXIT, STOP_BEFORE_EXIT, &[RUN_PROGRAMS.name, EXIT_RUSTIDE.name])];

    for (command, kind, stop_needs) in cases {
        for state in ["starting", "running", "paused"] {
            let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
            let before = (debugging.session(), asked_of_debugger(program.as_ref()));

            // Act
            let outcome = debugging.shell.run(command);
            debugging.shell.settle();

            // Assert
            let asked = question(&debugging);
            assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{command}, {state}: {outcome:?}");
            let told = (asked.get("kind"), asked.get("title"), asked.get("isUserOnly"), asked.get("causedBy"));
            assert_eq!(told, (Some(&json!(kind)), Some(&json!("Rustide")), Some(&json!(false)), Some(&json!("user"))), "{command}, {state}: {asked}");
            let names_the_program = asked.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("Zeta"));
            assert!(names_the_program, "{command}, {state}: the question does not name the program: {asked}");
            assert_eq!(answers_of(&asked), stop_or_cancel(stop_needs), "{command}, {state}");
            assert_eq!((debugging.session(), asked_of_debugger(program.as_ref())), before, "{command}, {state}: nothing has been done yet");
            assert_eq!((is_solution_open(&debugging), progress(&debugging)), (true, ExitProgress::Running), "{command}, {state}");
        }
    }
}

/// Covers DEBUGRUN-028, DEBUGRUN-078, EXITING-020, RECENTSLN-012, QUESTION-062 and MCPOPTIONS-043: an agent that answers Stop Debugging without Run
/// Programs, or without what follows needs, Open Solutions before the solution closes and Exit Rustide before an exit, is refused, whoever caused the question,
/// and the refusal names what is missing. The question stays open, the session goes on, the debugger is asked nothing, nothing closes, and no permission is on
/// afterwards.
#[test]
fn answer_question_when_an_agent_answers_stop_debugging_without_what_it_needs_should_be_refused_and_change_nothing() {
    // Arrange
    let cases: [(&'static str, bool, &[&'static str], &[&str]); 9] = [
        (CLOSE_SOLUTION, false, &[], &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]),
        (CLOSE_SOLUTION, false, &[OPEN_SOLUTIONS.name, EXIT_RUSTIDE.name], &[RUN_PROGRAMS.name]),
        (CLOSE_SOLUTION, false, &[RUN_PROGRAMS.name], &[OPEN_SOLUTIONS.name]),
        (CLOSE_SOLUTION, false, &[RUN_PROGRAMS.name, EXIT_RUSTIDE.name], &[OPEN_SOLUTIONS.name]),
        (CLOSE_SOLUTION, true, &[OPEN_SOLUTIONS.name], &[RUN_PROGRAMS.name]),
        (EXIT, false, &[], &[RUN_PROGRAMS.name, EXIT_RUSTIDE.name]),
        (EXIT, false, &[RUN_PROGRAMS.name], &[EXIT_RUSTIDE.name]),
        (EXIT, false, &[EXIT_RUSTIDE.name], &[RUN_PROGRAMS.name]),
        (EXIT, true, &[EXIT_RUSTIDE.name], &[RUN_PROGRAMS.name]),
    ];

    for (command, is_asked_by_the_agent, names_on, missing) in cases {
        let case = format!("{command}, asked by the agent: {is_asked_by_the_agent}, on: {names_on:?}");
        let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
        let asking =
            if is_asked_by_the_agent { run_as_agent(&debugging, command, &CommandArguments::default(), names_on) } else { debugging.shell.run(command) };
        let asked = question(&debugging);
        let before = (debugging.session(), asked_of_debugger(program.as_ref()));

        // Act
        let outcome = answer_as_agent(&debugging, "stop", names_on);
        debugging.shell.settle();

        // Assert
        assert!(matches!(asking, CommandOutcome::Asked { .. }), "{case}: {asking:?}");
        assert_eq!(asked.get("causedBy"), Some(&json!(if is_asked_by_the_agent { "agent" } else { "user" })), "{case}: {asked}");
        assert!(is_refused_for(&outcome, missing), "{case}: {outcome:?}");
        assert_eq!(question(&debugging), asked, "{case}: a refused answer leaves the question open");
        assert_eq!((debugging.session(), asked_of_debugger(program.as_ref())), before, "{case}: the session goes on");
        assert_eq!((is_solution_open(&debugging), progress(&debugging)), (true, ExitProgress::Running), "{case}: nothing closes");
        assert!(debugging.shell.context.read(AgentPermissions::names_on).is_empty(), "{case}: nothing that the agent ran turned a permission on");
    }
}

/// Covers DEBUGRUN-028 and QUESTION-062: Cancel is the way out, so an agent may give it without any permission. The question is gone, and everything is as
/// it was: the session goes on and still takes commands, the debugger was asked nothing, the solution is open and Rustide is not exiting.
#[test]
fn answer_question_when_an_agent_answers_cancel_should_need_nothing_and_leave_everything_as_it_is() {
    for command in [CLOSE_SOLUTION, EXIT] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state("paused").expect("the program is paused");
        let asking = debugging.shell.run(command);
        let before = (debugging.session(), asked_of_debugger(program.as_ref()));

        // Act
        let outcome = answer_as_agent(&debugging, "cancel", &[]);
        debugging.shell.settle();

        // Assert
        assert!(matches!(asking, CommandOutcome::Asked { .. }), "{command}: {asking:?}");
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(question_number(&debugging), None, "{command}: the question is still open");
        assert_eq!((debugging.session(), asked_of_debugger(program.as_ref())), before, "{command}: the session goes on as it was");
        assert_eq!((is_solution_open(&debugging), progress(&debugging)), (true, ExitProgress::Running), "{command}: nothing closes");
        assert!(debugging.shell.context.read(AgentPermissions::names_on).is_empty(), "{command}: nothing that the agent ran turned a permission on");
        let resumed = debugging.shell.run(CONTINUE);
        assert!(debugging.wait_for_session("running"), "{command}: the session takes no commands any more: {resumed:?}, {}", debugging.session());
    }
}

/// Covers DEBUGRUN-028, DEBUGRUN-022, EXITING-020 and RECENTSLN-012: Stop Debugging ends the session and then goes on with what was asked for, for a person and
/// for an agent that has what the answer needs: Run Programs, and Open Solutions before the solution closes or Exit Rustide before Rustide exits. The session
/// tells that it was stopped, the debugger was never asked to leave the program running and is gone, the question is gone, and the solution has closed or
/// Rustide has exited. No permission is on afterwards.
#[test]
fn answer_question_when_stop_debugging_is_answered_with_what_it_needs_should_end_the_session_and_go_on() {
    // Arrange
    let cases: [(&'static str, Option<&[&'static str]>); 4] = [
        (CLOSE_SOLUTION, None),
        (CLOSE_SOLUTION, Some(&[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name])),
        (EXIT, None),
        (EXIT, Some(&[RUN_PROGRAMS.name, EXIT_RUSTIDE.name])),
    ];

    for (command, agent_with) in cases {
        let case = format!("{command}, answered by an agent with: {agent_with:?}");
        let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
        let asking = debugging.shell.run(command);

        // Act
        let outcome = agent_with.map_or_else(|| answer_as_person(&debugging, "stop"), |names_on| answer_as_agent(&debugging, "stop", names_on));
        let has_ended = debugging.wait_for_session("stopped");
        let has_gone_on =
            debugging.shell.wait_until_shown(|_| if command == EXIT { progress(&debugging) == ExitProgress::Ended } else { !is_solution_open(&debugging) });

        // Assert
        assert!(matches!(asking, CommandOutcome::Asked { .. }), "{case}: {asking:?}");
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{case}: {outcome:?}");
        assert!(has_ended, "{case}: the session goes on: {}", debugging.session());
        assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }), "{case}");
        assert!(!is_program_left_running(program.as_ref()), "{case}: the program ends with the session");
        assert!(is_debugger_gone(program.as_ref()), "{case}: the debugger is still there");
        assert!(has_gone_on, "{case}: what was asked for did not go on");
        assert_eq!(question_number(&debugging), None, "{case}: a question is open");
        assert!(debugging.shell.context.read(AgentPermissions::names_on).is_empty(), "{case}: a permission is on");
    }
}

/// Covers DEBUGRUN-028: without a session nothing is asked, also after one has ended. The solution closes and Rustide exits as they always do.
#[test]
fn closing_commands_when_there_is_no_session_should_ask_nothing() {
    for command in [CLOSE_SOLUTION, EXIT] {
        for has_debugged_before in [false, true] {
            // Arrange
            let debugging = DebuggingShell::new().expect("the shell can be set up");
            if has_debugged_before {
                let first = debugging.start_running().expect("the program runs");
                first.exit(0);
                assert!(debugging.wait_for_session("stopped"), "the first session goes on: {}", debugging.session());
            }

            // Act
            let outcome = debugging.shell.run(command);
            let has_gone_on =
                debugging.shell.wait_until_shown(|_| if command == EXIT { progress(&debugging) == ExitProgress::Ended } else { !is_solution_open(&debugging) });

            // Assert
            let case = format!("{command}, debugged before: {has_debugged_before}");
            assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{case}: {outcome:?}");
            assert_eq!(question_number(&debugging), None, "{case}: a question is open");
            assert!(has_gone_on, "{case}: what was asked for did not go on");
        }
    }
}

/// Covers DEBUGRUN-028 with DEBUGRUN-076 and open question 6: while a debugger is still being started and has not answered yet, there is no session, so
/// nothing is asked. What was asked for goes on, the debugger is ended with what closes, and the state tells of no session that has ended.
#[test]
fn closing_commands_when_the_debugger_is_still_being_started_should_ask_nothing_and_end_the_debugger() {
    for command in [CLOSE_SOLUTION, EXIT] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        debugging.fake_adapter.leave_unanswered("initialize");
        let (_, program) = debugging.start_with(START).expect("the debugger is started");
        let is_asked = program.wait_for_request(|request| matches!(request, AdapterRequest::Initialize { .. })).is_some();
        let mut process = program.take_over().expect("the debugger is still there");

        // Act
        let outcome = debugging.shell.run(command);
        let has_gone_on =
            debugging.shell.wait_until_shown(|_| if command == EXIT { progress(&debugging) == ExitProgress::Ended } else { !is_solution_open(&debugging) });

        // Assert
        assert!(is_asked, "{command}: the debugger was not started");
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert_eq!(question_number(&debugging), None, "{command}: a question is open");
        assert!(has_gone_on, "{command}: what was asked for did not go on");
        assert!(process.wait_until_closed(), "{command}: the connection to the debugger is still open");
        assert_eq!(debugging.session(), json!({ "state": "stopped" }), "{command}: there was no session, so none has ended");
    }
}

/// Covers DEBUGRUN-028 with EXITING-014 and EXITING-021: when Rustide ends in a way that asks nothing, or the solution of the session is closed in another
/// way than by its command, nothing is asked. The debugger and the program are ended with what closes, as by Stop Debugging: the debugger is never asked to
/// leave the program running and is gone, and a session whose solution closed tells that it was stopped.
#[test]
fn session_when_rustide_exits_or_its_solution_closes_without_a_question_should_end_with_its_debugger() {
    for is_exit in [false, true] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");

        // Act
        if is_exit {
            debugging.shell.context.update(exit_rustide);
            debugging.shell.context.run_until_parked();
        } else {
            debugging.shell.close_solution();
        }
        let has_gone_on =
            debugging.shell.wait_until_shown(|_| if is_exit { progress(&debugging) == ExitProgress::Ended } else { !is_solution_open(&debugging) });

        // Assert
        assert_eq!(question_number(&debugging), None, "exit: {is_exit}: a question is open");
        assert!(has_gone_on, "exit: {is_exit}: what closes did not close");
        if !is_exit {
            assert!(debugging.wait_for_session("stopped"), "the session goes on: {}", debugging.session());
            assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }));
        }
        assert!(!is_program_left_running(program.as_ref()), "exit: {is_exit}: the program ends with the session");
        assert!(is_debugger_gone(program.as_ref()), "exit: {is_exit}: the debugger is still there");
    }
}
