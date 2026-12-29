//! The behavior test of AGENTS.md rule 62 for building single projects: an agent rebuilds one and reads how it went through MCP alone, against a real
//! workbench, once the user has turned on what it needs.

use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::{
    RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// How long the test waits for something to happen.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Covers BUILD-070, BUILD-072 and BUILD-074 through MCP: an agent may rebuild a project once Run Programs is on, names it by its name, is told which one there
/// is not, and reads what was built. The program that builds does not exist, so the rebuild fails.
#[test]
fn serve_mcp_when_an_agent_rebuilds_a_project_should_let_it_read_which_one_and_how_it_went() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("App.csproj"));
    fs::write(&project, "<Project />").expect("the file can be written");
    fs::write(&solution, r#"<Solution><Project Path="App.csproj" /></Solution>"#).expect("the file can be written");
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };

    // Act
    let refused = call("command_build_rebuild-project", json!({ "projects": "App" }));
    context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
    let unknown = call("command_build_rebuild-project", json!({ "projects": "Shop.Mail" }));
    let started = call("command_build_rebuild-project", json!({ "projects": "App" }));
    let deadline = Instant::now() + WAIT_LIMIT;
    let mut status = call("state_build_status", json!({})).0;
    while status.get("isRunning") != Some(&json!(false)) && Instant::now() < deadline {
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
        status = call("state_build_status", json!({})).0;
    }

    // Assert
    assert!(refused.1 && refused.0.to_string().contains(RUN_PROGRAMS.name), "{refused:?}");
    assert!(unknown.1 && unknown.0.to_string().contains("Shop.Mail"), "{unknown:?}");
    assert!(!started.1, "{started:?}");
    let current = status.get("current").cloned().unwrap_or_default();
    assert_eq!([current.get("kind"), current.get("state")], [Some(&json!("rebuild")), Some(&json!("failed"))], "{status}");
    let scope = current.get("scope").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(scope.len(), 1, "{status}");
    assert!(scope.iter().all(|path| path.as_str().is_some_and(|text| text.ends_with("App.csproj"))), "{status}");
}
