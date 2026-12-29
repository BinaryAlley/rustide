//! The behavior test of AGENTS.md rule 62 for the launch profiles: an agent makes one, fills it, chooses it and reads all of it through MCP alone, against a
//! real workbench, once the user has turned on what it needs.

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

/// Covers REFS-059, REFS-060 and REFS-065.
#[test]
fn serve_mcp_when_an_agent_works_with_launch_profiles_should_do_what_a_person_can() {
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
    let wait_for = |is_met: &dyn Fn(&Value) -> bool| {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            let state = call("state_debug_launch-profiles", json!({})).0;
            if is_met(&state) || Instant::now() >= deadline {
                return state;
            }
            thread::park_timeout(Duration::from_millis(5));
            context.executor().advance_clock(Duration::from_millis(5));
        }
    };
    let last_change_is = |number: u64| move |state: &Value| state["changes"][0] == json!({ "number": number, "state": "succeeded" });

    // Act
    let refused = call("command_debug_new-launch-profile", json!({ "name": "Team" }));
    context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
    let mut made = call("command_debug_new-launch-profile", json!({ "name": "Team" }));
    let deadline = Instant::now() + WAIT_LIMIT;
    while made.1 && Instant::now() < deadline {
        // The files are read in the background after the solution was opened.
        thread::park_timeout(Duration::from_millis(5));
        made = call("command_debug_new-launch-profile", json!({ "name": "Team" }));
    }
    wait_for(&last_change_is(1));
    let filled = call("command_debug_set-launch-action", json!({ "profile": "Team", "project": project.to_string_lossy(), "action": "start" }));
    wait_for(&last_change_is(2));
    let chosen = call("command_debug_select-launch-profile", json!({ "profile": "Team" }));
    let state = wait_for(&|_| true);
    let deleted = call("command_debug_delete-launch-profile", json!({ "profile": "Team" }));

    // Assert
    assert!(refused.1 && refused.0.to_string().contains(RUN_PROGRAMS.name), "{refused:?}");
    assert!(!made.1 && !filled.1 && !chosen.1, "{made:?} {filled:?} {chosen:?}");
    assert_eq!(state["chosenProfile"], json!({ "name": "Team", "isShared": false }), "{state}");
    assert_eq!(state["profiles"][0]["projects"][0]["action"], json!("start"), "{state}");
    assert!(deleted.1, "deleting needs a permission of its own: {deleted:?}");
    assert!(folder.path().join("Shop.slnLaunch.user").exists());
}
