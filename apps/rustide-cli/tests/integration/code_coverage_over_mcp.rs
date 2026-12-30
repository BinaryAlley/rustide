//! The behavior test of COVERAGE-120 to COVERAGE-123 through MCP: an agent reads the states of code coverage, switches the marks off and on, and may not clear
//! the results without the permission for it.

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result},
};

/// Covers COVERAGE-120, COVERAGE-122 and COVERAGE-123 through MCP.
#[test]
fn serve_mcp_when_an_agent_switches_the_marks_should_show_it_and_refuse_to_clear() {
    // Arrange
    let context = TestAppContext::single();
    let host = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let created = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()));
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &json!({}))]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let are_marks_shown = || call("state_code-coverage_results").0.pointer("/areMarksShown").cloned();

    // Act
    let at_first = are_marks_shown();
    let toggled = call("command_code-coverage_toggle-marks");
    let after = are_marks_shown();
    let cleared = call("command_code-coverage_clear");
    let file = call("state_code-coverage_file");

    // Assert
    assert!(created.is_ok());
    assert!(!toggled.1, "{toggled:?}");
    assert_eq!((at_first, after), (Some(Value::Bool(true)), Some(Value::Bool(false))));
    assert!(is_refused(Some(&cleared), "Discard Unsaved Work"), "{cleared:?}");
    assert!(!file.1 && file.0.pointer("/hasResults") == Some(&Value::Bool(false)), "{file:?}");
}
