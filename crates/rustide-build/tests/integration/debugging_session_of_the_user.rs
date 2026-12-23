//! Behavior tests for the requirements in specs/debugger/running-and-stepping.md about a session whose solution is left by opening another one
//! (DEBUGRUN-028, with open question 12), and about what an agent may do to a session that the user started (DEBUGRUN-073, DEBUGRUN-078; ADR 0006).

use std::{collections::BTreeSet, fs, io};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, asked_of_debugger};

/// The command that opens a solution, the one at `path` when it is given.
const OPEN_PROJECT_SOLUTION: &str = "file.open-project-solution";

/// The file name of the other solution, which lies in the folder of the open one, so that an agent may open it.
const OTHER_SOLUTION: &str = "Other.slnx";

/// Writes the other solution beside the open one, and returns the arguments that open it.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be written.
fn other_solution(debugging: &DebuggingShell) -> io::Result<CommandArguments> {
    let path = debugging.shell.path_of(OTHER_SOLUTION);
    fs::write(&path, "<Solution />")?;
    Ok(CommandArguments::default().with("path", path.to_string_lossy()))
}

/// Runs the command `id` with `arguments` as an agent does for whom exactly the permissions called `names_on` are on, and lets what it started settle.
fn run_as_agent(debugging: &DebuggingShell, id: &'static str, arguments: &CommandArguments, names_on: &[&'static str]) -> CommandOutcome {
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let outcome = debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run));
    debugging.shell.context.run_until_parked();
    outcome
}

/// Returns whether the other solution is the open one, as the state `workspace.solution` tells it.
fn is_other_solution_open(debugging: &DebuggingShell) -> bool {
    debugging.shell.state("workspace.solution").to_string().contains(OTHER_SOLUTION)
}

/// Returns whether the debugger of `program` is gone: it ended when it was asked to, or the connection to it was closed.
fn is_debugger_gone(program: Option<&FakeDebuggedProgram>) -> bool {
    program.is_some_and(|debugged| debugged.take_over().is_none_or(|mut process| process.wait_until_closed()))
}

/// Covers DEBUGRUN-028 with open question 12: opening another solution during a session asks nothing. The session ends with the solution that it belongs
/// to, as by Stop Debugging: it tells that it was stopped, the debugger was never asked to leave the program running and is gone, and the other solution
/// is open.
#[test]
fn open_project_solution_when_a_person_opens_another_solution_during_a_session_should_ask_nothing_and_end_the_session() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let arguments = other_solution(&debugging).expect("the other solution can be written");

        // Act
        let outcome = debugging.shell.run_with(OPEN_PROJECT_SOLUTION, &arguments);
        let has_ended = debugging.wait_for_session("stopped");
        let has_opened = debugging.shell.wait_until_shown(|_| is_other_solution_open(&debugging));

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{state}: {outcome:?}");
        assert_eq!(debugging.shell.state("shell.question").get("id").and_then(Value::as_u64), None, "{state}: a question is open");
        assert!(has_ended && has_opened, "{state}: the session is {}", debugging.session());
        assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }), "{state}");
        let asked = asked_of_debugger(program.as_ref());
        assert!(!asked.contains(&AdapterRequest::Disconnect { should_end_program: false }), "{state}: the program ends with the session: {asked:?}");
        assert!(is_debugger_gone(program.as_ref()), "{state}: the debugger is still there");
    }
}

/// Covers DEBUGRUN-073 and DEBUGRUN-078: stopping a session that the user started needs Run Programs, because it reaches into a program that the user
/// may be working in, and without the permission a session that exists is in the same state as before. That holds whatever would end the session, so an
/// agent that may open solutions but not run programs does not end the session of the user by opening another solution: the session goes on, and the
/// debugger is asked nothing.
///
/// What is wrong: opening another solution closes the open one, which ends the session with its program for whoever asked, so an agent without Run
/// Programs ends the program that the user is debugging.
#[test]
fn open_project_solution_when_an_agent_without_run_programs_opens_another_solution_should_leave_the_session_of_the_user_as_it_is() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let arguments = other_solution(&debugging).expect("the other solution can be written");
        let before = (debugging.session(), asked_of_debugger(program.as_ref()));

        // Act
        let outcome = run_as_agent(&debugging, OPEN_PROJECT_SOLUTION, &arguments, &[OPEN_SOLUTIONS.name]);
        debugging.shell.settle();

        // Assert
        let after = (debugging.session(), asked_of_debugger(program.as_ref()));
        assert_eq!(after, before, "{state}: the agent ended the session of the user; opening returned {outcome:?}");
    }
}
