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
    created.expect("the workbench can be set up");
    assert!(!toggled.1, "{toggled:?}");
    assert_eq!((at_first, after), (Some(Value::Bool(true)), Some(Value::Bool(false))));
    assert!(is_refused(Some(&cleared), "Discard Unsaved Work"), "{cleared:?}");
    assert!(!file.1 && file.0.pointer("/hasResults") == Some(&Value::Bool(false)), "{file:?}");
}

/// Covers COVERAGE-120 to COVERAGE-122 through MCP: an agent shows the window, chooses what it shows and reads that back.
#[test]
fn serve_mcp_when_an_agent_uses_the_window_should_show_what_it_chose() {
    // Arrange
    let context = TestAppContext::single();
    let host = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let created = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()));
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };

    // Act
    let chosen = [
        call("command_view_code-coverage", &json!({})),
        call("command_code-coverage_set-view", &json!({ "view": "log" })),
        call("command_code-coverage_group-by", &json!({ "grouping": "none" })),
    ];
    let window = call("state_code-coverage_window", &json!({}));
    let results = call("state_code-coverage_results", &json!({}));
    let hotspots = call("state_code-coverage_risk-hotspots", &json!({}));

    // Assert
    created.expect("the workbench can be set up");
    assert!(chosen.iter().all(|(_, is_error)| !is_error), "{chosen:?}");
    assert_eq!((window.0.pointer("/isShown"), window.0.pointer("/view")), (Some(&Value::Bool(true)), Some(&json!("log"))));
    assert_eq!(results.0.pointer("/grouping"), Some(&json!("none")));
    assert_eq!(hotspots.0.pointer("/foundCount"), Some(&json!(0)));
}
