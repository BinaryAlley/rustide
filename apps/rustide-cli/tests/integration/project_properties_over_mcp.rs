//! The behavior test of AGENTS.md rule 62 for the pages with the properties of projects: an agent opens one, changes properties and reads all of it through
//! MCP alone, against a real workbench, once the user has turned on what the commands of a build need.

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::{
    RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::{NodeKey, fixtures::FakeHostProgram};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// How long the test waits for something to happen.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Covers PROJPROP-001, PROJPROP-032 and PROJPROP-050.
#[test]
fn serve_mcp_when_an_agent_changes_properties_should_do_what_a_person_can() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("River.slnx"), folder.path().join("River.Gate.csproj"));
    fs::write(&project, "<Project>\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n").expect("the file can be written");
    fs::write(&solution, r#"<Solution><Project Path="River.Gate.csproj" /></Solution>"#).expect("the file can be written");
    let host = FakeHostProgram::reporting(&[(&project, Vec::new())]).expect("the program can be written");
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
    let holds = |text: &str| fs::read_to_string(&project).unwrap_or_default().contains(text);

    // Act
    let node = NodeKey::of_project(&project).to_string();
    let is_selected = wait_until(&|| !call("command_solution-explorer_select-node", json!({ "node": node })).1);
    let opened = call("command_solution-explorer_properties", json!({}));
    // The file is read in the background after the page opened.
    let is_set = wait_until(&|| !call("command_project-properties_set", json!({ "property": "nullable", "value": "disable" })).1);
    let is_written = wait_until(&|| holds("<Nullable>disable</Nullable>"));
    let state = call("state_project-properties_pages", json!({})).0;
    let event = json!({ "property": "pre-build-event", "value": "echo before" });
    let refused = call("command_project-properties_set", event.clone());
    context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
    let allowed = call("command_project-properties_set", event);

    // Assert
    assert!(is_selected && !opened.1 && is_set && is_written, "{opened:?}");
    assert_eq!(state["pages"][0]["title"], "River.Gate", "{state}");
    assert!(refused.1 && refused.0.to_string().contains(RUN_PROGRAMS.name), "{refused:?}");
    assert!(!allowed.1 && wait_until(&|| holds("echo before")), "{allowed:?}");
}
