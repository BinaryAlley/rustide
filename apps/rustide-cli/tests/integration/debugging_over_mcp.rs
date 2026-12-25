//! The behavior test of AGENTS.md rule 62 for the debugging session: an agent reads the state of the session and runs its commands through MCP alone,
//! against a real workbench whose debugger is a fake. While Run Programs is off, each command is refused before anything happens (DEBUGRUN-078).

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_host_protocol::StartTarget;
use rustide_user_interface::fixtures::{expect_other_threads, with_mcp_on};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// How long the test waits for the language host to report the project.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The tools of the commands of a debugging session, in the order of DEBUGRUN-075, and those that start one again or run it to a place (DEBUGRUN-123,
/// DEBUGRUN-124).
const SESSION_TOOLS: [&str; 10] = [
    "command_debug_start",
    "command_debug_continue",
    "command_debug_stop-debugging",
    "command_debug_break-all",
    "command_debug_step-into",
    "command_debug_step-over",
    "command_debug_step-out",
    "command_debug_restart",
    "command_editor_run-to-cursor",
    "command_editor_force-run-to-cursor",
];

/// The tools of the states that a refused command leaves as they are: the session, the starts and the builds.
const STATE_TOOLS: [&str; 3] = ["state_debug_session", "state_debug_starts", "state_build_status"];

/// Covers DEBUGRUN-071, DEBUGRUN-073 and DEBUGRUN-078: through MCP an agent reads `debug.session` and `debug.starts` without a permission, and each command
/// of a session is refused with the name of the permission while Run Programs is off, although a program could be started. Nothing happens then: the session,
/// the starts and the builds are as before, no debugger is started, and no permission is on afterwards.
#[test]
fn serve_mcp_when_run_programs_is_off_should_refuse_each_command_of_a_debugging_session_before_anything_happens() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("Zeta").join("Zeta.csproj"));
    fs::create_dir_all(folder.path().join("Zeta")).expect("the folder can be made");
    fs::write(&project, "<Project />").expect("the project can be written");
    fs::write(&solution, r#"<Solution><Project Path="Zeta/Zeta.csproj" /></Solution>"#).expect("the solution can be written");
    let zeta = StartTarget { command: "Zeta.exe".to_owned(), arguments: Vec::new(), working_directory: "bin/Zeta".to_owned(), is_console_program: true };
    let host = FakeHostProgram::reporting_programs(&[(&project, Some(zeta))]).expect("the program can be written");
    let fake_adapter = FakeDebugAdapter::answering();
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let workbench = context
        .update(|app| Workbench::create_with_debugger(app, host.launch_options(), git_that_reads_nothing(), fake_adapter.connector()))
        .expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &json!({}))]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let deadline = Instant::now() + WAIT_LIMIT;
    while call("state_debug_startup-items").0.get("itemCount") != Some(&json!(1)) && Instant::now() < deadline {
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
    }

    let startup_items = call("state_debug_startup-items");

    // Act
    let before = STATE_TOOLS.map(call);
    let refusals = SESSION_TOOLS.map(call);
    let after = STATE_TOOLS.map(call);
    let permissions = call("state_mcp_permissions");

    // Assert
    assert_eq!(startup_items.0.get("itemCount"), Some(&json!(1)), "there is a program that could be started: {startup_items:?}");
    for (tool, refusal) in SESSION_TOOLS.iter().zip(&refusals) {
        assert!(is_refused(Some(refusal), "Run Programs"), "{tool}: {refusal:?}");
    }
    let [session, starts, _builds] = &before;
    assert_eq!(session, &(json!({ "state": "stopped" }), false), "the session is read without a permission");
    assert_eq!(starts, &(json!({ "isStarting": false, "starts": [] }), false), "the starts are read without a permission");
    assert_eq!(after, before, "a refusal changes nothing");
    assert_eq!(fake_adapter.start_count(), 0, "no debugger was started");
    let is_off = |permission: &Value| permission.get("isOn") == Some(&json!(false));
    assert!(!permissions.1 && permissions.0.as_array().is_some_and(|all| !all.is_empty() && all.iter().all(is_off)), "{permissions:?}");
}
