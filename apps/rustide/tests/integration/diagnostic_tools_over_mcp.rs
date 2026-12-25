//! Integration tests for Diagnostic Tools as an attached agent runs and reads it, and for its row in the Debug menu (specs/debugger/diagnostic-tools.md;
//! AGENTS.md rules 61 and 62).

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use serde_json::{Value, json};

use crate::mcp_shell::{Agent, McpShell, settings_with};

/// Returns the state `state` as `agent` reads it, or null when it gets none.
fn state_as(shell: &McpShell, agent: &Agent, state: &str) -> Value {
    match shell.ask(agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }) {
        Ok(AutomationResponse::State { value, .. }) => value,
        _ => Value::Null,
    }
}

/// Returns whether the window is open.
fn is_open(shell: &McpShell) -> bool {
    let windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    windows.iter().any(|window| window.get("id") == Some(&json!("diagnostic-tools")) && window.get("isOpen") == Some(&json!(true)))
}

/// Covers DIAGTOOLS-003, DIAGTOOLS-101, DIAGTOOLS-120 and DIAGTOOLS-121: an attached agent opens the window, which was closed, reads that nothing was
/// collected, and goes to the tab Events. Without a session there is nothing to zoom, and no program to take a snapshot of (DIAGTOOLS-081).
#[test]
fn run_command_when_an_agent_uses_diagnostic_tools_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Run Programs"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let was_open = is_open(&shell);

    // Act
    let shown = shell.run_as(&agent, "view.diagnostic-tools", &[]);
    let events = shell.run_as(&agent, "diagnostic-tools.show-events", &[]);
    let zoomed = shell.run_as(&agent, "diagnostic-tools.zoom-in", &[]);
    let taken = shell.run_as(&agent, "diagnostic-tools.take-snapshot", &[]);
    shell.settle();
    let (collected, window) = (state_as(&shell, &agent, "debug.diagnostic-tools"), state_as(&shell, &agent, "diagnostic-tools.window"));

    // Assert
    assert_eq!((was_open, is_open(&shell)), (false, true));
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(is_completed(&shown) && is_completed(&events), "{shown:?} {events:?}");
    assert!(!is_completed(&zoomed), "{zoomed:?}");
    assert!(matches!(&taken, Some(RunOutcome::Failed { message }) if !message.contains("Run Programs")), "{taken:?}");
    assert_eq!(collected.get("collection"), Some(&json!("notStarted")), "{collected}");
    assert!(collected.get("message").is_some_and(Value::is_string), "{collected}");
    assert_eq!(window.get("selectedTab"), Some(&json!("events")), "{window}");
}

/// Covers DIAGTOOLS-003: with the feature there, the row Debug > Windows > Show Diagnostic Tools works and is not marked as not implemented.
#[test]
fn debug_menu_when_diagnostic_tools_are_there_should_have_a_row_that_works() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");

    // Act
    let menus = shell.state("shell.menus");

    // Assert
    let find = |rows: &Value, field: &str, wanted: &str| {
        rows.as_array().and_then(|all| all.iter().find(|row| row.get(field) == Some(&json!(wanted)))).cloned().unwrap_or_default()
    };
    let debug = find(&menus, "label", "Debug");
    let windows = find(debug.get("items").or_else(|| debug.get("rows")).unwrap_or(&Value::Null), "label", "Windows");
    let row = find(windows.get("items").or_else(|| windows.get("rows")).unwrap_or(&Value::Null), "command", "view.diagnostic-tools");
    assert_eq!((row.get("isImplemented"), row.get("shortcut")), (Some(&json!(true)), Some(&json!("Ctrl+Alt+F2"))), "{windows}");
}
