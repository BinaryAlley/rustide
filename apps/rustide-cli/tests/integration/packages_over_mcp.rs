//! The behavior test of AGENTS.md rule 62 for a restore of a person: an agent follows it through MCP alone, in a real workbench of a user who has switched
//! MCP on (specs/packages/restore-on-open.md).

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::{expect_other_threads, with_mcp_on};
use rustide_workspace::fixtures::{FakeHostProgram, SolutionFileFixture};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// Covers RESTORE-040, RESTORE-041 and RESTORE-032: with MCP on and every permission off, an agent reads that nothing is being restored, is told what it needs
/// to restore, needs nothing to cancel, and cannot change the settings.
#[test]
fn serve_mcp_when_a_person_has_a_solution_open_should_let_an_agent_follow_restores_only() {
    // Arrange
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let host = FakeHostProgram::reporting_programs(&[]).expect("the program can be written");
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution = solution_fixture.create();
    open_solution_as_a_person(&context, &workbench, solution.path()).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, arguments)]);
        context.run_until_parked();
        (tool_result(responses.first()), format!("{responses:?}"))
    };

    // Act
    let (_, restored) = call("command_packages_restore", &json!({}));
    let (_, cancelled) = call("command_packages_cancel-restore", &json!({}));
    let ((_, is_setting_refused), _) = call("command_options_set-value", &json!({ "setting": "packages.download-missing", "value": "false" }));
    let ((state, is_state_refused), _) = call("state_packages_restore", &json!({}));

    // Assert
    assert!(restored.contains("Run Programs"), "{restored}");
    assert!(!cancelled.contains("Run Programs"), "cancelling needs no permission: {cancelled}");
    assert!(is_setting_refused, "an agent changed what is downloaded");
    assert!(!is_state_refused, "{state}");
    assert_eq!(state, json!({ "isRunning": false, "startedBy": null, "result": null, "failedProjects": [] }));
}
