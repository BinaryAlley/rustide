//! The behavior test of AGENTS.md rule 62 for restoring packages: what an agent reads and may do through MCP alone, against a real workbench.

use std::path::PathBuf;

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionFileFixture};
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// Covers RESTORE-040 and RESTORE-041: an agent reads whether packages are restored, needs Run Programs to restore them, and may cancel without a permission.
/// There is no language host here, so no project can be read and nothing is restored by itself.
#[test]
fn serve_mcp_when_an_agent_works_with_packages_should_tell_their_state_and_refuse_to_restore() {
    // Arrange
    let context = TestAppContext::single();
    let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution = solution_fixture.create();
    open_solution_as_a_person(&context, &workbench, solution.path()).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        tool_call(2, "command_packages_restore", &json!({})),
        tool_call(3, "command_packages_cancel-restore", &json!({})),
        tool_call(4, "state_packages_restore", &json!({})),
    ];

    // Act
    let responses = mcp_session(&context, &client, Vec::new(), &messages);

    // Assert
    let results: Vec<(Value, bool)> = responses.iter().skip(1).map(|response| tool_result(Some(response))).collect();
    assert!(is_refused(results.first(), "Run Programs"), "{results:?}");
    assert!(!is_refused(results.get(1), "Run Programs"), "cancelling needs no permission: {results:?}");
    let idle = json!({ "isRunning": false, "startedBy": null, "result": null, "failedProjects": [] });
    assert_eq!(results.get(2), Some(&(idle, false)));
}
