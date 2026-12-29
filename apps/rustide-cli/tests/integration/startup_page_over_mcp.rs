//! The behavior test of AGENTS.md rule 62 for the page "Configure Startup Projects": an agent opens it, makes a profile in it, writes it and reads all of it
//! through MCP alone, against a real workbench, once the user has turned on what writing needs.

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_host_protocol::StartTarget;
use rustide_user_interface::{
    RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// How long the test waits for something to happen.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Covers REFS-040, REFS-065, REFS-070 and REFS-071.
#[test]
fn serve_mcp_when_an_agent_works_in_the_startup_page_should_do_what_a_person_can() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("App.csproj"));
    fs::write(&project, "<Project />").expect("the file can be written");
    fs::write(&solution, r#"<Solution><Project Path="App.csproj" /></Solution>"#).expect("the file can be written");
    let program = StartTarget { command: "App.exe".to_owned(), arguments: Vec::new(), working_directory: "bin".to_owned(), is_console_program: true };
    let host = FakeHostProgram::reporting_programs(&[(&project, Some(program))]).expect("the program can be written");
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let wait_until = |is_met: &dyn Fn() -> bool| {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met() {
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(Duration::from_millis(5));
            context.executor().advance_clock(Duration::from_millis(5));
        }
        true
    };

    // Act
    let opened = call("command_solution-explorer_configure-startup-projects", json!({}));
    // The files are read in the background after the solution was opened.
    let is_chosen = wait_until(&|| !call("command_debug_set-startup-page-choice", json!({ "choice": "multiple" })).1);
    let filled = call("command_debug_set-startup-page-action", json!({ "project": project.to_string_lossy(), "action": "start" }));
    let state = call("state_debug_startup-page", json!({})).0;
    let refused = call("command_debug_confirm-startup-page", json!({}));
    context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
    let confirmed = call("command_debug_confirm-startup-page", json!({}));
    let is_closed = wait_until(&|| call("state_debug_startup-page", json!({})).0.is_null());
    let profiles = call("state_debug_launch-profiles", json!({})).0;

    // Assert
    assert!(!opened.1 && is_chosen && !filled.1, "{opened:?} {filled:?}");
    assert_eq!((&state["choice"], &state["rows"][0]["action"], &state["hasChanges"]), (&json!("multiple"), &json!("start"), &json!(true)), "{state}");
    assert!(refused.1 && refused.0.to_string().contains(RUN_PROGRAMS.name), "{refused:?}");
    assert!(!confirmed.1 && is_closed, "{confirmed:?}");
    assert_eq!(profiles["chosenProfile"], json!({ "name": "New Profile", "isShared": false }), "{profiles}");
    assert!(folder.path().join("Shop.slnLaunch.user").exists());
}
