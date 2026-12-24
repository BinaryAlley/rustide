//! Behavior tests for the commands of a debugging session: their ids, labels and shortcuts, when each is enabled, and what each does to the session and asks
//! of the debugger (specs/debugger/running-and-stepping.md, DEBUGRUN-075).

use std::path::Path;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, DebuggedThreadId, fixtures::FakeDebugAdapter};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{
        BREAK_ALL, CONTINUE, DebuggingShell, MAIN_THREAD, SESSION_COMMANDS, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING, asked_of_debugger, launch_of,
    },
    startup_item::path_text,
};

/// The command that starts the startup project without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";

/// The command of the startup item.
const SELECT_STARTUP_ITEM: &str = "debug.select-startup-item";

/// Whether each of [`SESSION_COMMANDS`] is enabled without a session.
const ENABLED_WITHOUT_A_SESSION: [bool; 7] = [true, false, false, false, true, false, false];

/// Whether each of [`SESSION_COMMANDS`] is enabled in each state of a session, as the table of DEBUGRUN-075 says. The states are named as the state
/// `debug.session` names them.
const ENABLED: [(&str, [bool; 7]); 4] = [
    ("stopped", ENABLED_WITHOUT_A_SESSION),
    ("starting", [false, false, true, false, false, false, false]),
    ("running", [false, false, true, true, false, false, false]),
    ("paused", [true, true, true, false, true, true, true]),
];

/// Chooses the project at `relative` in the solution's folder as the startup project.
fn choose_startup_project(debugging: &DebuggingShell, relative: &str) -> CommandOutcome {
    let arguments = CommandArguments::default().with("project", debugging.shell.path_of(relative).to_string_lossy());
    debugging.shell.run_with(SELECT_STARTUP_ITEM, &arguments)
}

/// Covers DEBUGRUN-075: each command of a session is registered with the id, the label and the shortcut of the table and with no other shortcut, and does
/// something when run, since all of them belong to stage 1.
#[test]
fn session_commands_when_registered_should_have_the_labels_and_shortcuts_of_the_table() {
    // Arrange
    let cases = [
        (START, "Start", Some("F5")),
        (CONTINUE, "Continue", None),
        (STOP_DEBUGGING, "Stop Debugging", Some("Shift+F5")),
        (BREAK_ALL, "Break All", Some("Ctrl+Alt+Break")),
        (STEP_INTO, "Step Into", Some("F11")),
        (STEP_OVER, "Step Over", Some("F10")),
        (STEP_OUT, "Step Out", Some("Shift+F11")),
    ];
    let shell = BuildShell::new().expect("the shell can be set up");

    for (id, label, shortcut) in cases {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));
        let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)));

        // Assert
        let registered = command.map(|command| (command.label, command.shortcut, command.more_shortcuts.to_vec()));
        assert_eq!(registered, Some((label, shortcut, Vec::new())), "command: {id}");
        assert!(is_implemented, "command: {id}");
    }
}

/// Covers DEBUGRUN-075 and DEBUGRUN-001: each command is enabled in the states of the session that the table names, and in no other.
#[test]
fn session_commands_when_the_session_is_in_each_state_should_be_enabled_as_the_table_says() {
    for (state, expected) in ENABLED {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let enabled = SESSION_COMMANDS.map(|id| debugging.shell.is_enabled(id));

        // Assert
        assert_eq!(enabled, expected, "{state}: {SESSION_COMMANDS:?}");
    }
}

/// Covers DEBUGRUN-075: a command that is not enabled fails, says in which state the session is, and changes nothing: not the session, not the starts, no
/// build starts, and the debugger is asked nothing. A person is not told of a permission (DEBUGRUN-078).
#[test]
fn session_commands_when_run_while_not_enabled_should_fail_say_the_state_and_change_nothing() {
    for (state, enabled) in ENABLED {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let before = (debugging.look(), asked_of_debugger(program.as_ref()));

        for (id, _) in SESSION_COMMANDS.into_iter().zip(enabled).filter(|(_, is_enabled)| !is_enabled) {
            // Act
            let outcome = debugging.shell.run(id);

            // Assert
            let message = if let CommandOutcome::Failed { message } = &outcome { message.to_lowercase() } else { String::new() };
            assert!(message.contains(state), "{state}, {id}: the failure does not name the state of the session: {outcome:?}");
            assert!(!message.contains("permission"), "{state}, {id}: {outcome:?}");
            assert_eq!((debugging.look(), asked_of_debugger(program.as_ref())), before, "{state}, {id}");
        }
        debugging.shell.settle();
        assert_eq!((debugging.look(), asked_of_debugger(program.as_ref())), before, "{state}: something happened later");
        assert!(debugging.shell.host.try_next_start().is_none(), "{state}: a process was started to build");
    }
}

/// Covers DEBUGRUN-075 and STARTBAR-006: without a session, Start and Step Into are enabled exactly when Start Without Debugging is: not while a build runs
/// and not without a solution, but beside a program that was started without the debugger, which is no session.
#[test]
fn start_and_step_into_when_there_is_no_session_should_be_enabled_when_start_without_debugging_is() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let shell = &debugging.shell;
    let enabled = || [START_WITHOUT_DEBUGGING, START, STEP_INTO].map(|id| shell.is_enabled(id));

    // Act
    let at_rest = enabled();
    let mut build = shell.start_build().expect("the build starts");
    let while_a_build_runs = enabled();
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the engine reads");
    let build_end = shell.wait_for_end();
    shell.run(START_WITHOUT_DEBUGGING);
    shell.take_started_build().expect("the start builds first").send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the engine reads");
    let runs_without_the_debugger = debugging.wait_for_start("running");
    let beside_a_program = enabled();
    let session_beside_a_program = debugging.session();
    shell.close_solution();
    let without_a_solution = enabled();

    // Assert
    assert!(build_end == "succeeded" && runs_without_the_debugger, "the build ended as {build_end}; starts: {}", shell.state("debug.starts"));
    let situations =
        [("at rest", at_rest), ("while a build runs", while_a_build_runs), ("beside a program", beside_a_program), ("without a solution", without_a_solution)];
    for (situation, [without_debugging, start, step_into]) in situations {
        assert_eq!((start, step_into), (without_debugging, without_debugging), "{situation}");
    }
    let [[is_enabled_at_rest, ..], [is_enabled_while_a_build_runs, ..]] = [at_rest, while_a_build_runs];
    assert!(is_enabled_at_rest && !is_enabled_while_a_build_runs, "Start Without Debugging is enabled at rest and not while a build runs");
    assert_eq!(session_beside_a_program, json!({ "state": "stopped" }), "a program that runs without the debugger is no session");
}

/// Covers DEBUGRUN-075 and DEBUGRUN-002: Start is called Continue while the session is paused, and by its own name again when the session has ended.
#[test]
fn start_when_the_session_is_paused_should_be_called_continue() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let label = || debugging.shell.context.read(|app| CommandDispatcher::label(app, CommandId::new(START))).to_string();
    let at_rest = label();

    // Act
    let _program = debugging.start_paused().expect("the program pauses");
    let while_paused = label();
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let after_the_session = label();

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!(while_paused, "Continue");
    assert!(at_rest.starts_with("Start"), "at rest: {at_rest}");
    assert_eq!(after_the_session, at_rest);
}

/// Covers DEBUGRUN-075 and DEBUGRUN-077, with STARTBAR-022, steps 2, 4 and 5: Start builds the solution first and returns with the number of the start as
/// soon as the build has started. Its start is one under the debugger. Until the build has ended, neither a debugger nor a program is started, no state says
/// that a program runs, and the commands that need a program or start one are disabled and start nothing more.
#[test]
fn start_when_run_without_a_session_should_build_first_and_return_the_number_of_the_start() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let outcome = debugging.shell.run(START);
    let build = debugging.started_build(&outcome);
    let while_building = [START, STEP_INTO, CONTINUE, BREAK_ALL, STEP_OVER, STEP_OUT].map(|id| debugging.shell.is_enabled(id));
    let again = debugging.shell.run(START);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    let build = build.expect("the start builds first");
    assert_eq!(build.request.solution_path, debugging.shell.path_of("Shop.slnx").to_string_lossy());
    let start = debugging.newest_start();
    assert_eq!((start.get("number"), start.get("state"), start.get("buildNumber")), (Some(&json!(1)), Some(&json!("building")), Some(&json!(1))));
    assert_eq!((start.get("name"), start.get("withDebugger")), (Some(&json!("Zeta")), Some(&json!(true))));
    assert_eq!(start.get("project"), Some(&path_text(&debugging.shell, "Zeta/Zeta.csproj")));
    assert_eq!(debugging.is_starting(), Some(true));
    assert_eq!(while_building, [false; 6]);
    assert_eq!(debugging.starts().len(), 1, "the disabled command starts nothing: {again:?}");
    let session_state = debugging.session().get("state").cloned();
    assert!(session_state != Some(json!("running")) && session_state != Some(json!("paused")), "nothing runs before the debugger said so: {session_state:?}");
    assert_eq!((debugging.fake_adapter.start_count(), debugging.starter.asked().len()), (0, 0), "nothing is started before the build has ended");
}

/// Covers DEBUGRUN-075 and DEBUGRUN-020, with STARTBAR-022, step 3, and STARTBAR-013: when the build has succeeded, the program of the startup project is
/// handed to the debugger with its start target, Start lets it run, and nothing but the debugger starts it.
#[test]
fn start_when_the_build_succeeds_should_hand_the_program_of_the_startup_project_to_the_debugger() {
    for (project, name) in [("Zeta/Zeta.csproj", "Zeta"), ("Alpha/Alpha.csproj", "Alpha")] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        choose_startup_project(&debugging, project);

        // Act
        let program = debugging.start_running().expect("the program runs");

        // Assert
        let launch = launch_of(&program).expect("the debugger was asked to launch a program");
        assert!(Path::new(&launch.program).ends_with(format!("{name}.exe")), "{name}: {launch:?}");
        assert_eq!(launch.arguments, ["--verbose", "two words"], "{name}");
        assert!(Path::new(&launch.working_directory).ends_with(Path::new("bin").join(name)), "{name}: {launch:?}");
        assert!(!launch.should_stop_at_entry, "{name}: Start lets the program run");
        let session = debugging.session();
        assert_eq!((session.get("name"), session.get("project")), (Some(&json!(name)), Some(&path_text(&debugging.shell, project))), "{name}");
        assert_eq!((debugging.fake_adapter.start_count(), debugging.starter.asked().len()), (1, 0), "{name}: the debugger starts the program, nothing else");
        assert_eq!(debugging.shell.current()["state"], json!("succeeded"), "{name}");
    }
}

/// Covers DEBUGRUN-075 and DEBUGRUN-020, with STARTBAR-022, step 3: when the build fails, neither the debugger nor the program is started, the start says
/// why, and there was no session.
#[test]
fn start_when_the_build_fails_should_start_neither_the_debugger_nor_the_program() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let outcome = debugging.shell.run(START);
    let mut build = debugging.started_build(&outcome).expect("the start builds first");

    // Act
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 2]).expect("the engine reads");
    let is_not_started = debugging.wait_for_start("notStarted");

    // Assert
    assert!(is_not_started, "the start goes on: {}", debugging.newest_start());
    let start = debugging.newest_start();
    let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default();
    assert!(reason.contains("Zeta") && reason.contains("the build failed"), "reason: {reason}");
    assert_eq!((start.get("withDebugger"), start.get("processId"), debugging.is_starting()), (Some(&json!(true)), None, Some(false)));
    debugging.shell.settle();
    assert_eq!((debugging.fake_adapter.start_count(), debugging.starter.asked().len()), (0, 0), "something was started after the build failed");
    assert_eq!(debugging.session(), json!({ "state": "stopped" }));
}

/// Covers DEBUGRUN-075, with STARTBAR-022, step 1, and STARTBAR-014: with a startup project that builds no program, Start and Step Into fail and say why;
/// nothing is built and nothing starts.
#[test]
fn start_and_step_into_when_the_startup_project_is_a_library_should_fail_and_build_nothing() {
    for command in [START, STEP_INTO] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        choose_startup_project(&debugging, "Lib/Lib.csproj");
        let before = debugging.look();

        // Act
        let outcome = debugging.shell.run(command);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Lib")), "{command}: {outcome:?}");
        assert_eq!(debugging.look(), before, "{command}");
        assert!(debugging.shell.host.try_next_start().is_none(), "{command}: a process was started to build");
    }
}

/// Covers DEBUGRUN-075, DEBUGRUN-021 and DEBUGRUN-076: without a session, Step Into builds and starts the startup item as Start does and returns the
/// number of the start, and the program pauses at its first statement, for the reason `entry`, and stays there.
#[test]
fn step_into_when_there_is_no_session_should_start_one_that_pauses_at_the_first_statement() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let (outcome, _program) = debugging.start_with(STEP_INTO).expect("the session starts");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(has_paused, "the program does not pause: {}", debugging.session());
    let session = debugging.session();
    assert_eq!((session.get("state"), session.get("pauseCount"), session.get("startNumber")), (Some(&json!("paused")), Some(&json!(1)), Some(&json!(1))));
    assert_eq!((session.get("pauseReason"), session.get("pausedThread")), (Some(&json!("entry")), Some(&json!(MAIN_THREAD))));
    let start = debugging.newest_start();
    assert_eq!((start.get("withDebugger"), start.get("state"), start.get("name")), (Some(&json!(true)), Some(&json!("running")), Some(&json!("Zeta"))));
}

/// Covers DEBUGRUN-021, DEBUGRUN-075 and DEBUGRUN-076: without a session, Step Over does what Step Into does. It builds and starts the startup item, returns
/// the number of the start, and the program pauses at its first statement and stays there: the debugger is asked for no step.
#[test]
fn step_over_when_there_is_no_session_should_start_one_that_pauses_at_the_first_statement() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let (outcome, program) = debugging.start_with(STEP_OVER).expect("the session starts");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(has_paused, "the program does not pause: {}", debugging.session());
    let session = debugging.session();
    let told = ["state", "pauseCount", "startNumber", "pauseReason", "pausedThread"].map(|name| session.get(name).cloned().unwrap_or_default());
    assert_eq!(told, [json!("paused"), json!(1), json!(1), json!("entry"), json!(MAIN_THREAD)]);
    assert!(launch_of(&program).is_some_and(|launch| launch.should_stop_at_entry), "{program:?}");
    assert_eq!(asked_of_debugger(Some(&program)), [], "the debugger was asked for more than the start");
}

/// Covers DEBUGRUN-021 and DEBUGRUN-075, with STARTBAR-006 and STARTBAR-014: without a session, Step Over is enabled exactly when Step Into is. With a startup
/// project that builds no program it fails, says why, and builds nothing.
#[test]
fn step_over_when_there_is_no_session_should_have_the_conditions_of_step_into() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let shell = &debugging.shell;
    let enabled = || [STEP_INTO, STEP_OVER].map(|id| shell.is_enabled(id));

    // Act
    let at_rest = enabled();
    let mut build = shell.start_build().expect("the build starts");
    let while_a_build_runs = enabled();
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the engine reads");
    let build_end = shell.wait_for_end();
    choose_startup_project(&debugging, "Lib/Lib.csproj");
    let before = debugging.look();
    let of_a_library = shell.run(STEP_OVER);
    let after = debugging.look();
    shell.close_solution();
    let without_a_solution = enabled();

    // Assert
    assert_eq!(build_end, "succeeded");
    assert_eq!([at_rest, while_a_build_runs, without_a_solution], [[true; 2], [false; 2], [false; 2]]);
    assert!(matches!(&of_a_library, CommandOutcome::Failed { message } if message.contains("Lib")), "{of_a_library:?}");
    assert_eq!(after, before);
    assert!(shell.host.try_next_start().is_none(), "a process was started to build");
}

/// Covers DEBUGRUN-075, DEBUGRUN-030 and DEBUGRUN-076: each step command asks the debugger for its own kind of step in the thread that paused, and when the
/// step has ended the session is paused again, for the reason `step` and one pause further. What else a session asks of its debugger is not looked at.
#[test]
fn step_commands_when_the_session_is_paused_should_ask_the_debugger_for_their_kind_of_step() {
    // Arrange
    let thread_id = DebuggedThreadId::new(MAIN_THREAD);
    let cases = [
        (STEP_INTO, AdapterRequest::StepInto { thread_id }),
        (STEP_OVER, AdapterRequest::StepOver { thread_id }),
        (STEP_OUT, AdapterRequest::StepOut { thread_id }),
    ];

    for (command, step) in cases {
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        let program = debugging.start_paused().expect("the program pauses");

        // Act
        let outcome = debugging.shell.run(command);
        let has_paused_again = debugging.wait_for_pause(2);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(has_paused_again, "{command}: the step does not end: {}", debugging.session());
        let session = debugging.session();
        assert_eq!((session.get("pauseReason"), session.get("pausedThread")), (Some(&json!("step")), Some(&json!(MAIN_THREAD))), "{command}");
        assert!(asked_of_debugger(Some(&program)).contains(&step), "{command}: the debugger was not asked for this kind of step: {program:?}");
        assert_eq!(debugging.starts().len(), 1, "{command}: a step starts nothing");
    }
}

/// Covers DEBUGRUN-075 and DEBUGRUN-076: Continue, and Start while the session is paused, let the program run on. The debugger is asked for that, nothing
/// is built or started again, and the state keeps the count of the pauses and drops what the pause told.
#[test]
fn continue_and_start_when_the_session_is_paused_should_let_the_program_run_on() {
    for command in [CONTINUE, START] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        let program = debugging.start_paused().expect("the program pauses");

        // Act
        let outcome = debugging.shell.run(command);
        let runs_on = debugging.wait_for_session("running");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(runs_on, "{command}: the program does not run on: {}", debugging.session());
        let session = debugging.session();
        assert_eq!(session.get("pauseCount"), Some(&json!(1)), "{command}");
        assert_eq!((session.get("pauseReason"), session.get("pausedThread"), session.get("pauseText")), (None, None, None), "{command}");
        let is_asked_to_run_on = asked_of_debugger(Some(&program)).iter().any(|request| matches!(request, AdapterRequest::Resume { .. }));
        assert!(is_asked_to_run_on, "{command}: the debugger was not asked to let the program run on: {program:?}");
        assert_eq!((debugging.starts().len(), debugging.fake_adapter.start_count()), (1, 1), "{command}: a paused session is not started again");
        assert!(debugging.shell.host.try_next_start().is_none(), "{command}: a process was started to build");
    }
}

/// Covers DEBUGRUN-075, DEBUGRUN-024 and DEBUGRUN-076: Break All asks the debugger to pause the running program, and the session is paused then, for the
/// reason `break`.
#[test]
fn break_all_when_the_program_runs_should_pause_it_for_the_reason_break() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let program = debugging.start_running().expect("the program runs");

    // Act
    let outcome = debugging.shell.run(BREAK_ALL);
    let has_paused = debugging.wait_for_pause(1);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(has_paused, "the program does not pause: {}", debugging.session());
    let session = debugging.session();
    assert_eq!((session.get("pauseReason"), session.get("pausedThread")), (Some(&json!("break")), Some(&json!(MAIN_THREAD))));
    let is_asked_to_pause = asked_of_debugger(Some(&program)).iter().any(|request| matches!(request, AdapterRequest::Pause { .. }));
    assert!(is_asked_to_pause, "the debugger was not asked to pause the program: {program:?}");
}

/// Covers DEBUGRUN-076 and DEBUGRUN-074: no state says that the program is paused or runs before the debugger said so. When the debugger refuses to pause
/// the program or to let it run on, the session stays as it is.
#[test]
fn session_when_the_debugger_refuses_what_a_command_asks_should_stay_as_it_is() {
    for (state, command, refused) in [("running", BREAK_ALL, "pause"), ("paused", CONTINUE, "continue")] {
        // Arrange
        let fake_adapter = FakeDebugAdapter::answering();
        fake_adapter.refuse(refused, "the program cannot do that now");
        let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
        let program = if state == "paused" { debugging.start_paused() } else { debugging.start_running() }.expect("the session gets into the state");
        let before = debugging.session();

        // Act
        debugging.shell.run(command);
        let is_asked = debugging.shell.wait_until_shown(|_| !asked_of_debugger(Some(&program)).is_empty());
        debugging.shell.settle();

        // Assert
        assert!(is_asked, "{command}: the debugger was not asked: {program:?}");
        assert_eq!(debugging.session(), before, "{command}: the debugger refused, so the session is {state} as before");
    }
}

/// Covers DEBUGRUN-075, DEBUGRUN-022, DEBUGRUN-076 and DEBUGRUN-077: Stop Debugging ends the session at once while it is starting, running or paused. The
/// state tells that it was stopped, without an exit code; the debugger is never asked to leave the program running; the start of a program that ran has
/// ended without an exit code; and the commands are enabled as without a session.
#[test]
fn stop_debugging_when_there_is_a_session_should_end_it_and_tell_that_it_was_stopped() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let outcome = debugging.shell.run(STOP_DEBUGGING);
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{state}");
        assert!(has_ended, "{state}: the session goes on: {}", debugging.session());
        assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }), "{state}");
        let asked = asked_of_debugger(program.as_ref());
        assert!(!asked.contains(&AdapterRequest::Disconnect { should_end_program: false }), "{state}: the program ends with the session: {asked:?}");
        assert_eq!(debugging.is_starting(), Some(false), "{state}");
        if state != "starting" {
            assert!(debugging.wait_for_start("ended"), "{state}: the start goes on: {}", debugging.newest_start());
            assert_eq!(debugging.newest_start().get("exitCode"), None, "{state}: the program did not end by itself");
        }
        assert_eq!(SESSION_COMMANDS.map(|id| debugging.shell.is_enabled(id)), ENABLED_WITHOUT_A_SESSION, "{state}");
    }
}
