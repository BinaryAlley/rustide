//! Behavior tests for what an agent may do with a debugging session (specs/debugger/running-and-stepping.md, DEBUGRUN-073 and DEBUGRUN-078; ADR 0006): each
//! command of a session needs Run Programs, a refusal comes before anything happens, and the states are read without a permission.

use gpui::App;
use rustide_commands::{AgentAccess, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, RUN_PROGRAMS, StateRegistry};
use serde_json::json;

use crate::{
    build_shell::BuildShell,
    debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, SESSION_COMMANDS, START, STEP_OVER, STOP_DEBUGGING, asked_of_debugger, is_refused},
};

/// The commands of the Debug menu (DEBUGRUN-013) that will start, stop, pause or move a program and are not those of a session.
const PLANNED_COMMANDS: [&str; 7] = [
    "debug.detach-all",
    "debug.terminate-all",
    "debug.restart",
    "debug.performance-profiler",
    "debug.relaunch-performance-profiler",
    "debug.attach-to-process",
    "debug.reattach-to-process",
];

/// Covers DEBUGRUN-078 and DEBUGRUN-073: each command of a session names Run Programs, and nothing else, from the moment it is registered.
#[test]
fn session_commands_when_registered_should_each_need_run_programs() {
    // Arrange
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    let shell = BuildShell::new().expect("the shell can be set up");

    for id in SESSION_COMMANDS {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.map(|registered| registered.agent_access), Some(runs_programs), "command: {id}");
    }
}

/// Covers DEBUGRUN-084 (ADR 0006): each command of the Debug menu that will start, stop, pause or move a program names Run Programs from the moment it is
/// registered, also while it does nothing yet, and an agent without the permission is refused. The two of the profiler start the program that they measure.
///
/// What is wrong: the two of the profiler are registered as harmless.
#[test]
fn planned_commands_that_move_a_program_when_registered_should_each_need_run_programs() {
    // Arrange
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let mut wrong = Vec::new();

    for id in PLANNED_COMMANDS {
        // Act
        let command = debugging.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));
        let outcome = debugging.run_as_agent(id);

        // Assert
        let access = command.map(|registered| registered.agent_access);
        if access != Some(runs_programs) || !is_refused(&outcome) {
            wrong.push(format!("{id}: {access:?}, {outcome:?}"));
        }
    }
    assert!(wrong.is_empty(), "commands that an agent may run without {}:\n{}", RUN_PROGRAMS.name, wrong.join("\n"));
}

/// Covers DEBUGRUN-078 and DEBUGRUN-073: without a session, each command is refused to an agent for whom Run Programs is off, also those that are not
/// enabled then, and the refusal names the permission. Nothing happens: no build starts, no program and no debugger is started, the session and the starts
/// are as before, and no permission is on afterwards.
#[test]
fn session_commands_when_an_agent_runs_them_without_the_permission_should_be_refused_before_anything_happens() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let before = debugging.look();

    for id in SESSION_COMMANDS {
        // Act
        let outcome = debugging.run_as_agent(id);

        // Assert
        assert!(is_refused(&outcome), "{id}: {outcome:?}");
        assert_eq!(debugging.look(), before, "{id}");
        assert!(debugging.shell.host.try_next_start().is_none(), "{id}: a process was started to build");
    }
    debugging.shell.settle();
    assert_eq!(debugging.look(), before, "something happened later");
    let no_starts = json!({ "isStarting": false, "starts": [] });
    assert_eq!((&before["session"], &before["starts"]), (&json!({ "state": "stopped" }), &no_starts));
    assert_eq!((&before["startedProgramCount"], &before["startedDebuggerCount"]), (&json!(0), &json!(0)));
    assert!(debugging.shell.host.try_next_start().is_none(), "a process was started to build");
    assert!(debugging.shell.context.read(AgentPermissions::names_on).is_empty(), "nothing that the agent ran turned a permission on");
}

/// Covers DEBUGRUN-078 and DEBUGRUN-073: while a person's session is starting, runs or is paused, each command is refused to an agent for whom Run Programs
/// is off: stopping and pausing too, because they reach into a program that the user may be working in. The session is in the same state as before, the
/// debugger is asked nothing, `debug.starts` has no new start, and nothing is built.
#[test]
fn session_commands_when_an_agent_runs_them_in_a_session_of_the_user_should_leave_the_session_as_it_is() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let before = (debugging.look(), asked_of_debugger(program.as_ref()));

        for id in SESSION_COMMANDS {
            // Act
            let outcome = debugging.run_as_agent(id);

            // Assert
            assert!(is_refused(&outcome), "{state}, {id}: {outcome:?}");
            assert_eq!((debugging.look(), asked_of_debugger(program.as_ref())), before, "{state}, {id}");
        }
        debugging.shell.settle();
        assert_eq!((debugging.look(), asked_of_debugger(program.as_ref())), before, "{state}: something happened later");
        assert_eq!(before.0.pointer("/session/state"), Some(&json!(state)));
        assert!(debugging.shell.host.try_next_start().is_none(), "{state}: a process was started to build");
    }
}

/// Covers DEBUGRUN-078: with Run Programs on, Start goes on for an agent as for a person: it returns the number of the start, builds, and the program runs
/// under the debugger.
#[test]
fn start_when_an_agent_runs_it_with_the_permission_should_build_and_start_under_the_debugger() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    debugging.let_agents_run_programs();

    // Act
    let outcome = debugging.run_as_allowed_agent(START);
    let program = debugging.finish_start(&outcome).expect("the start goes on");
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(is_running, "the program does not run: {}, {program:?}", debugging.session());
    let start = debugging.newest_start();
    assert_eq!((start.get("number"), start.get("withDebugger"), start.get("state")), (Some(&json!(1)), Some(&json!(true)), Some(&json!("running"))));
    assert_eq!(debugging.fake_adapter.start_count(), 1);
}

/// Covers DEBUGRUN-078 and DEBUGRUN-021: with Run Programs on, Step Over without a session starts one for an agent as for a person, which pauses at the first
/// statement.
#[test]
fn step_over_when_an_agent_runs_it_with_the_permission_and_without_a_session_should_start_one_that_pauses() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    debugging.let_agents_run_programs();

    // Act
    let outcome = debugging.run_as_allowed_agent(STEP_OVER);
    let program = debugging.finish_start(&outcome).expect("the start goes on");
    let has_paused = debugging.wait_for_pause(1);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(has_paused, "the program does not pause: {}, {program:?}", debugging.session());
    assert_eq!(debugging.session().get("pauseReason"), Some(&json!("entry")));
}

/// Covers DEBUGRUN-078 and DEBUGRUN-073: with Run Programs on, an agent pauses, steps, continues and stops a session as a person does. The permission is
/// all that stands between an agent and these commands.
#[test]
fn session_commands_when_an_agent_runs_them_with_the_permission_should_do_what_they_do_for_a_person() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("running").expect("the program runs");

    // Act
    let break_all = (debugging.run_as_allowed_agent(BREAK_ALL), debugging.wait_for_pause(1));
    let step_over = (debugging.run_as_allowed_agent(STEP_OVER), debugging.wait_for_pause(2));
    let resume = (debugging.run_as_allowed_agent(CONTINUE), debugging.wait_for_session("running"));
    let stop_debugging = (debugging.run_as_allowed_agent(STOP_DEBUGGING), debugging.wait_for_session("stopped"));

    // Assert
    let commands = [("Break All", break_all), ("Step Over", step_over), ("Continue", resume), ("Stop Debugging", stop_debugging)];
    for (command, (outcome, has_followed)) in commands {
        assert_eq!((outcome, has_followed), (CommandOutcome::Completed, true), "{command}: {}", debugging.session());
    }
    assert_eq!(debugging.session().pointer("/lastEnd/how"), Some(&json!("stopped")));
}

/// Covers DEBUGRUN-078 and DEBUGRUN-073: the states `debug.session` and `debug.starts` are read without a permission. An agent for whom every permission
/// is off reads what a person reads.
#[test]
fn session_and_starts_when_an_agent_reads_them_without_a_permission_should_tell_what_a_person_reads() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("paused").expect("the program pauses");
    let read = |app: &mut App| ["debug.session", "debug.starts"].map(|state| StateRegistry::read(app, state));

    // Act
    let as_an_agent = debugging.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read));

    // Assert
    let as_a_person = debugging.shell.context.update(read);
    assert_eq!(as_an_agent, as_a_person);
    let [session, starts] = as_an_agent;
    assert_eq!(session.as_ref().and_then(|told| told.get("state")), Some(&json!("paused")));
    assert_eq!(starts.as_ref().and_then(|told| told.pointer("/starts/0/withDebugger")), Some(&json!(true)));
}
