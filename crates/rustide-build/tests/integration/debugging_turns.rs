//! Behavior tests for whom the file of a pause is opened when a person and an agent take turns in the session of an agent and the debugger refuses one of
//! them (specs/debugger/running-and-stepping.md, DEBUGRUN-081 with DEBUGRUN-076), and for what an agent reads while it waits (DEBUGRUN-033, DEBUGRUN-079).

use std::{collections::BTreeSet, fs, path::Path};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_editor_view::register_text_editor;
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS, StateRegistry};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, START, STEP_OVER};

/// The name of the file that lies outside the folders of the agent.
const CLOSED_FILE: &str = "Vault.cs";

/// The agent of these tests, which may use the folder of the solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Runs the command `id` for `origin`; an agent has the permission Run Programs and no other.
fn run_for(debugging: &DebuggingShell, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
    let outcome = debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, BTreeSet::from([RUN_PROGRAMS.name]), run));
    debugging.shell.context.run_until_parked();
    outcome
}

/// Lets the debugger tell a frame in the file at `path` at every pause from now on.
fn lead_to(debugging: &DebuggingShell, path: &Path) {
    let source = json!({"name": "a name of the debugger", "path": path.to_string_lossy()});
    let frame = json!({"id": 10, "name": "Shelf.Fill()", "line": 1, "column": 1, "endLine": 1, "endColumn": 12, "moduleId": "m", "source": source});
    debugging.fake_adapter.set_frames(vec![frame]);
}

/// Returns whether a document of [`CLOSED_FILE`] is open.
fn is_closed_file_open(debugging: &DebuggingShell) -> bool {
    let documents = debugging.shell.state("shell.documents");
    let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().any(|document| document.get("path").and_then(Value::as_str).is_some_and(|path| path.ends_with(CLOSED_FILE)))
}

/// Starts a program for the agent with a debugger that refuses every step, and pauses it at a breakpoint in no file.
///
/// # Errors
///
/// Returns what did not happen.
fn paused_session_of_an_agent() -> Result<(DebuggingShell, FakeDebuggedProgram), String> {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("next", "not now");
    let debugging = DebuggingShell::with_debugger(fake_adapter)?;
    debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    debugging.let_agents_run_programs();
    let starting = run_for(&debugging, AGENT, START);
    let program = debugging.finish_start(&starting)?;
    if !debugging.wait_for_session("running") {
        return Err(format!("the program does not run: {}", debugging.session()));
    }
    program.pause("breakpoint");
    if debugging.wait_for_pause(1) { Ok((debugging, program)) } else { Err(format!("the program does not pause: {}", debugging.session())) }
}

/// Covers DEBUGRUN-081: in the session of an agent, whoever let the program run last counts. A step that the debugger refused let nothing run (DEBUGRUN-076),
/// so a pause that the debugger tells after a person's refused step is still one of the agent, and a file that is closed to the agent is not opened.
///
/// What is wrong: the person counts as soon as the debugger is asked, also when it refuses.
#[test]
fn pause_when_the_debugger_refused_the_step_of_a_person_should_still_count_for_the_agent() {
    // Arrange
    let (debugging, program) = paused_session_of_an_agent().expect("the program pauses");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let closed = elsewhere.path().join(CLOSED_FILE);
    fs::write(&closed, "class Shelf\n{\n}\n").expect("the source file can be written");
    let stepping = run_for(&debugging, CommandOrigin::User, STEP_OVER);
    let is_refused = debugging.shell.wait_until_shown(|waiting| waiting.status_bar().contains("not now"));
    lead_to(&debugging, &closed);

    // Act
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(2);
    debugging.shell.settle();

    // Assert
    assert!(stepping == CommandOutcome::Completed && is_refused && has_paused, "{stepping:?}, the session is {}", debugging.session());
    assert!(!is_closed_file_open(&debugging), "a file that is closed to the agent was opened in its session");
}

/// Covers DEBUGRUN-033 and DEBUGRUN-079: an agent without a permission that reads `debug.session` again learns of the next pause by a `pauseCount` that grew,
/// and of the end by the `state`. A step that ends at a breakpoint is told as paused by the breakpoint.
#[test]
fn session_when_an_agent_reads_it_again_should_tell_the_next_pause_and_the_end() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("paused").expect("the session gets into the state");
    let program = program.expect("a paused session has a program");
    debugging.fake_adapter.leave_unanswered("next");
    let read = || {
        let session = debugging
            .shell
            .context
            .update(|app| CommandDispatcher::run_with_permissions(app, AGENT, BTreeSet::new(), |agent_app| StateRegistry::read(agent_app, "debug.session")));
        let session = session.unwrap_or_default();
        ["state", "pauseCount", "pauseReason"].map(|name| session.get(name).cloned().unwrap_or_default())
    };
    let first = read();

    // Act
    debugging.shell.run(STEP_OVER);
    program.report("continued", json!({ "threadId": 1, "allThreadsContinued": true }));
    let has_run = debugging.wait_for_session("running");
    let between = read();
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(2);
    let second = read();
    program.exit(0);
    let has_ended = debugging.wait_for_session("stopped");
    let last = read();

    // Assert
    assert!(has_run && has_paused && has_ended, "the session is {}", debugging.session());
    assert_eq!(first, [json!("paused"), json!(1), json!("breakpoint")]);
    assert_eq!(between, [json!("running"), json!(1), Value::Null]);
    assert_eq!(second, [json!("paused"), json!(2), json!("breakpoint")]);
    assert_eq!(last, [json!("stopped"), Value::Null, Value::Null]);
}
