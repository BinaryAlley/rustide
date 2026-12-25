//! Behavior tests for Restart (specs/debugger/running-and-stepping.md, DEBUGRUN-124): it ends the debugging session and starts the same project again.

use std::{sync::Arc, time::Duration};

use gpui::App;
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOutcome, PermissionNeed};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{CommandDispatcher, DebugService, PlaceStarter, RUN_PROGRAMS, RunPlace, SolutionBuilds};
use rustide_workspace::{STANDSTILL_LOOK_INTERVAL, SourcePosition};
use serde_json::json;

use crate::debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, STEP_INTO, STOP_DEBUGGING, asked_of_debugger, is_refused, launch_of};

/// Ends the session and starts its project again.
const RESTART: &str = "debug.restart";

/// Returns why `outcome` failed, or nothing when it did not.
fn message_of(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// Returns the number, the state and the name of the project of each start of `debugging`, the newest first.
fn starts(debugging: &DebuggingShell) -> Vec<[serde_json::Value; 3]> {
    debugging.starts().iter().map(|start| ["number", "state", "name"].map(|name| start.get(name).cloned().unwrap_or_default())).collect()
}

/// Covers DEBUGRUN-124: the program that runs or is paused is ended at once, and after a build the same project runs under a new debugger. The command returns
/// the number of the new start.
#[test]
fn restart_when_there_is_a_program_should_end_it_and_start_its_project_again() {
    for state in ["running", "paused"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let is_enabled = debugging.shell.is_enabled(RESTART);
        let outcome = debugging.shell.run(RESTART);
        let has_ended = debugging.wait_for_session("stopped") && debugging.session().pointer("/lastEnd/how") == Some(&json!("stopped"));
        let count_during_build = debugging.fake_adapter.start_count();
        let _next_program = debugging.finish_start(&outcome).expect("the start goes on");
        let is_running = debugging.wait_for_start("running") && debugging.wait_for_session("running");

        // Assert
        assert_eq!((is_enabled, outcome, has_ended), (true, CommandOutcome::Started { operation: 2 }, true), "{state}");
        assert_eq!((count_during_build, is_running), (1, true), "{state}: the build comes first");
        assert_eq!(starts(&debugging), [[json!(2), json!("running"), json!("Zeta")], [json!(1), json!("ended"), json!("Zeta")]], "{state}");
    }
}

/// Covers DEBUGRUN-124: the new session does not pause at the first statement, also when the one before was begun by Step Into, and is of the same project,
/// also when another one is the startup item by now.
#[test]
fn restart_when_the_session_was_begun_otherwise_should_start_the_same_project_without_a_pause_at_its_beginning() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let (_, first_program) = debugging.start_with(STEP_INTO).expect("the program starts");
    let has_paused = debugging.wait_for_pause(1);
    let alpha = CommandArguments::default().with("project", debugging.shell.path_of("Alpha/Alpha.csproj").to_string_lossy());
    let chosen = debugging.shell.run_with("debug.select-startup-item", &alpha);

    // Act
    let outcome = debugging.shell.run(RESTART);
    let next_program = debugging.finish_start(&outcome).expect("the start goes on");
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert_eq!((has_paused, chosen, is_running), (true, CommandOutcome::Completed, true), "{}", debugging.session());
    let [first, next] = [&first_program, &next_program].map(|program| launch_of(program).expect("the debugger was handed a program"));
    assert_eq!((first.should_stop_at_entry, next.should_stop_at_entry), (true, false));
    assert_eq!((next.program, next.arguments, next.working_directory), (first.program, first.arguments, first.working_directory));
}

/// Covers DEBUGRUN-124 and DEBUGRUN-120: a place that the program was started to is not run to again.
#[test]
fn restart_when_the_program_was_started_to_a_place_should_not_run_to_it_again() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let place = RunPlace { path: debugging.shell.path_of("Zeta/Cart.cs"), start: SourcePosition { line: 5, column: Some(9) }, is_forced: false };
    let started = debugging.shell.context.update(|app| PlaceStarter::of(app).map(|starter| (starter.start)(place, app)));
    debugging.shell.context.run_until_parked();
    let mut build = debugging.shell.take_started_build().expect("a build was started");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let is_running = debugging.wait_for_session("running");
    let first_program = debugging.fake_adapter.next_program().expect("the debugger was started");

    // Act
    let outcome = debugging.shell.run(RESTART);
    let next_program = debugging.finish_start(&outcome).expect("the start goes on");
    let is_running_again = debugging.wait_for_session("running");

    // Assert
    assert_eq!((started, is_running, is_running_again), (Some(Ok(1)), true, true));
    let is_told = |program: &FakeDebuggedProgram| program.requests().iter().any(|request| matches!(request, AdapterRequest::SetBreakpoints { .. }));
    assert_eq!((is_told(&first_program), is_told(&next_program)), (true, false));
}

/// Covers DEBUGRUN-124: when the build fails the program stays ended, and the start and the status bar say so as after Start.
#[test]
fn restart_when_the_build_fails_should_leave_the_program_ended_and_say_so() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("running").expect("the program runs");

    // Act
    let outcome = debugging.shell.run(RESTART);
    let mut build = debugging.started_build(&outcome).expect("a build was started");
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the build is followed");
    let is_given_up = debugging.wait_for_start("notStarted");

    // Assert
    assert!(is_given_up, "{:?}", debugging.newest_start());
    assert_eq!((debugging.session().get("state"), debugging.fake_adapter.start_count()), (Some(&json!("stopped")), 1));
    assert_eq!(debugging.newest_start().get("reason"), Some(&json!("Zeta was not started, because the build failed.")));
    assert_eq!(debugging.shell.status_bar(), "Zeta was not started, because the build failed.");
}

/// Covers DEBUGRUN-124, BUILD-021 and OUTSIDE-041: when another program has changed a file with unsaved changes, Restart asks before it does anything else.
/// Until the answer the program goes on, nothing is built, and the command cannot run again. After the answer to save it is ended, and the start goes on.
#[test]
fn restart_when_another_program_has_changed_a_file_should_ask_before_it_ends_the_program() {
    for state in ["running", "paused"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        debugging.shell.open_document_changed_by_others("Customer.cs");
        let session_before = debugging.session();

        // Act
        let outcome = debugging.shell.run(RESTART);
        let question = debugging.shell.state("shell.question");
        let while_asking = (debugging.session(), debugging.shell.is_enabled(RESTART), debugging.shell.host.try_next_start().is_some());
        let start_while_asking = debugging.newest_start();
        let second = debugging.shell.run(RESTART);
        let answered = debugging.shell.answer("save-mine");
        let has_ended = debugging.wait_for_session("stopped");
        let _next_program = debugging.finish_start(&outcome).expect("the start goes on");

        // Assert
        let is_asked = question.get("kind").and_then(|kind| kind.as_str()).is_some_and(|kind| kind.starts_with("documents.save-over-changes"));
        assert!(is_asked, "{state}: {question}");
        assert_eq!(while_asking, (session_before, false, false), "{state}");
        assert_eq!([start_while_asking["state"].clone(), start_while_asking["buildNumber"].clone()], [json!("saving"), json!(null)], "{state}");
        assert!(message_of(&second).starts_with("Restart cannot run now"), "{state}: {second:?}");
        assert_eq!((outcome, answered, has_ended), (CommandOutcome::Started { operation: 2 }, CommandOutcome::Completed, true), "{state}");
        assert!(debugging.wait_for_session("running"), "{state}: {}", debugging.session());
        assert_eq!((debugging.shell.is_dirty(), debugging.starts().len()), (Some(false), 2), "{state}");
    }
}

/// Covers DEBUGRUN-124 and OUTSIDE-041: after Cancel, and when a file cannot be saved, the program runs on or stays paused at the same place, nothing is built,
/// and what is said about the start names the file. Restart can be used again.
#[test]
fn restart_when_not_every_file_is_saved_should_leave_the_program_as_it_was() {
    for (state, is_cancelled) in [("running", true), ("paused", true), ("running", false), ("paused", false)] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let saved = if is_cancelled {
            debugging.shell.open_document_changed_by_others("Customer.cs");
            None
        } else {
            Some(debugging.shell.open_changed_document("Customer.cs").1)
        };
        let session_before = debugging.session();
        let asked_before = asked_of_debugger(program.as_ref());

        // Act
        let outcome = debugging.shell.run(RESTART);
        if let Some(saved) = saved {
            saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
        } else {
            debugging.shell.answer("cancel");
        }
        let is_given_up = debugging.wait_for_start("notStarted");
        debugging.shell.settle();

        // Assert
        let case = format!("{state}, cancelled: {is_cancelled}");
        assert_eq!((outcome, is_given_up), (CommandOutcome::Started { operation: 2 }, true), "{case}: {}", debugging.newest_start());
        assert_eq!(debugging.session(), session_before, "{case}: the place of the pause is part of the state");
        assert_eq!(asked_of_debugger(program.as_ref()), asked_before, "{case}: the debugger was asked for something");
        assert!(debugging.newest_start().to_string().contains("Customer.cs"), "{case}: {}", debugging.newest_start());
        assert!(debugging.shell.status_bar().contains("Customer.cs"), "{case}: {}", debugging.shell.status_bar());
        assert_eq!((debugging.shell.is_dirty(), debugging.fake_adapter.start_count()), (Some(true), 1), "{case}");
        assert!(debugging.shell.host.try_next_start().is_none(), "{case}: a build was started");
        assert!(debugging.shell.is_enabled(RESTART), "{case}");
    }
}

/// Covers DEBUGRUN-124: when the program is gone before the files are saved, the start goes on all the same.
#[test]
fn restart_when_the_program_is_ended_while_the_files_are_saved_should_start_the_project_again() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("running").expect("the program runs");
    let (_path, saved) = debugging.shell.open_changed_document("Customer.cs");
    let outcome = debugging.shell.run(RESTART);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");

    // Act
    saved.try_send(Ok(())).expect("the document waits");
    debugging.shell.settle();
    let _next_program = debugging.finish_start(&outcome).expect("the start goes on");

    // Assert
    assert!(has_ended && debugging.wait_for_session("running"), "{}", debugging.session());
    assert_eq!(starts(&debugging), [[json!(2), json!("running"), json!("Zeta")], [json!(1), json!("ended"), json!("Zeta")]]);
}
/// Covers DEBUGRUN-124: pressed again before the new session is there, it is not enabled, fails, and starts nothing more.
#[test]
fn restart_when_it_is_pressed_twice_should_start_once() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("running").expect("the program runs");

    // Act
    let first = debugging.shell.run(RESTART);
    let is_enabled_during_build = debugging.shell.is_enabled(RESTART);
    let second = debugging.shell.run(RESTART);
    let _next_program = debugging.finish_start(&first).expect("the start goes on");
    let is_running = debugging.wait_for_session("running");
    debugging.shell.settle();

    // Assert
    assert_eq!((first, is_enabled_during_build, is_running), (CommandOutcome::Started { operation: 2 }, false, true));
    assert!(message_of(&second).starts_with("Restart cannot run now"), "{second:?}");
    assert_eq!((debugging.starts().len(), debugging.fake_adapter.start_count()), (2, 2));
    assert!(debugging.shell.host.try_next_start().is_none(), "a second build was started");
}

/// Covers DEBUGRUN-124: without a session, and while one is starting, it is not enabled, fails, and changes nothing.
#[test]
fn restart_when_no_program_runs_should_fail_and_change_nothing() {
    for state in ["stopped", "starting"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let before = debugging.look();

        // Act
        let is_enabled = debugging.shell.is_enabled(RESTART);
        let outcome = debugging.shell.run(RESTART);
        debugging.shell.settle();

        // Assert
        assert!(!is_enabled && message_of(&outcome).contains(state), "{state}: {outcome:?}");
        assert_eq!(debugging.look(), before, "{state}");
    }
}

/// Covers DEBUGRUN-124: when the project could not be started again, because nothing may be built, the command says why and the session goes on.
#[test]
fn restart_when_nothing_may_be_built_should_say_why_and_let_the_session_go_on() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("paused").expect("the program pauses");
    debugging.shell.context.update(|app| SolutionBuilds::hold(app, "tests", "Tests are running."));
    let before = debugging.look();

    // Act
    let outcome = debugging.shell.run(RESTART);
    debugging.shell.settle();

    // Assert
    assert_eq!(message_of(&outcome), "Tests are running.");
    assert_eq!(debugging.look(), before);
}

/// Covers DEBUGRUN-124 and DEBUGRUN-078: an agent needs Run Programs. Refused, it changes nothing; with the permission it restarts as a person does.
#[test]
fn restart_when_an_agent_runs_it_should_need_run_programs() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("paused").expect("the program pauses");
    let before = debugging.look();

    // Act
    let command = debugging.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(RESTART))).expect("the command is registered");
    let without = debugging.run_as_agent(RESTART);
    let after_refusal = debugging.look();
    debugging.let_agents_run_programs();
    let allowed = debugging.run_as_allowed_agent(RESTART);
    let _next_program = debugging.finish_start(&allowed).expect("the start goes on");
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert_eq!(command.agent_access, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    assert!(is_refused(&without), "{without:?}");
    assert_eq!(after_refusal, before);
    assert_eq!((allowed, is_running), (CommandOutcome::Started { operation: 2 }, true));
}

/// Covers DEBUGRUN-130 with DEBUGRUN-124 and DEBUGRUN-022: while the program stands still because of the debugger, Restart and Stop Debugging are enabled and
/// work as always, and the program of the next session is not said to stand still.
#[test]
fn restart_when_the_program_stands_still_should_work_as_stop_debugging_does() {
    for way_out in [RESTART, STOP_DEBUGGING] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state("paused").expect("the program is paused");
        let set_clock = |app: &mut App| DebugService::global(app).update(app, |service, _| service.set_processor_clock(Arc::new(|_| Some(Duration::ZERO))));
        debugging.shell.context.update(set_clock);
        debugging.shell.run(CONTINUE);
        assert!(debugging.wait_for_session("running"), "{way_out}: the program runs on");
        debugging.shell.run(BREAK_ALL);
        assert!(debugging.wait_for_session("paused"), "{way_out}: the program is paused by Break All");
        debugging.shell.run(CONTINUE);
        let stands_still = || debugging.session().get("isStandingStill") == Some(&json!(true));
        let is_found = debugging.shell.wait_until(|shell| {
            shell.context.executor().advance_clock(STANDSTILL_LOOK_INTERVAL);
            stands_still()
        });

        // Act
        let is_enabled = debugging.shell.is_enabled(way_out);
        let outcome = debugging.shell.run(way_out);
        let has_ended = debugging.wait_for_session("stopped") && debugging.session().pointer("/lastEnd/how") == Some(&json!("stopped"));

        // Assert
        assert_eq!((is_found, is_enabled, has_ended), (true, true, true), "{way_out}: {outcome:?}");
        if way_out == RESTART {
            let _next_program = debugging.finish_start(&outcome).expect("the start goes on");
            assert!(debugging.wait_for_session("running"), "the project is started again");
        }
        assert!(!stands_still(), "{way_out}: {}", debugging.session());
    }
}
