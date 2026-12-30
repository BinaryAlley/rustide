//! The behavior test of AGENTS.md rule 62 for the NuGet windows: an agent opens one and reads it through MCP alone, against a real workbench of a user who has
//! switched MCP on and no permission (specs/packages/nuget-window.md).

use std::fs;

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::{expect_other_threads, with_mcp_on};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// Covers NUGET-041, NUGET-042, NUGET-043, NUGET-071, NUGET-093 and NUGET-101: without a permission an agent opens the window of a project and that of the
/// solution and reads them, and what would ask a source or change the project is refused, with the name of the permission it needs.
#[test]
fn serve_mcp_when_an_agent_opens_a_nuget_window_should_let_it_read_and_ask_no_source() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let project = folder.path().join("Shop.csproj");
    let solution = folder.path().join("Shop.slnx");
    fs::write(&project, "<Project />").expect("the file can be written");
    fs::write(&solution, "<Solution><Project Path=\"Shop.csproj\" /></Solution>").expect("the file can be written");
    let host = FakeHostProgram::reporting_programs(&[(&project, None)]).expect("the program can be written");
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, arguments)]);
        context.run_until_parked();
        (tool_result(responses.first()), format!("{responses:?}"))
    };

    // Act
    let ((_, is_opening_refused), opened) = call("command_packages_manage", &json!({ "project": "Shop.csproj" }));
    let ((window, _), _) = call("state_packages_window", &json!({}));
    let (_, searched) = call("command_packages_search", &json!({ "text": "tea" }));
    let (_, installed) = call("command_packages_install", &json!({}));
    let ((_, is_solution_refused), solution_opened) = call("command_packages_manage-solution", &json!({}));
    let ((solution_window, _), _) = call("state_packages_window", &json!({}));

    // Assert
    assert!(!is_opening_refused, "{opened}");
    assert_eq!((&window["project"], &window["page"]), (&json!("Shop"), &json!("installed")), "{window}");
    assert!(!is_solution_refused, "{solution_opened}");
    assert_eq!((&solution_window["isSolution"], &solution_window["project"]), (&json!(true), &Value::Null), "{solution_window}");
    assert!(searched.contains("Ask Package Sources"), "{searched}");
    assert!(installed.contains("Run Programs") || installed.contains("Ask Package Sources"), "{installed}");
}
