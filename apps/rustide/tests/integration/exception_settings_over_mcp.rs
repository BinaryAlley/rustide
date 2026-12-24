//! Integration tests for Exception Settings as an attached agent runs and reads it, and for its row in the Debug menu (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-064 to DEBUGRUN-069; AGENTS.md rules 61 and 62).

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::DebugLimitsShell,
    mcp_shell::{Agent, McpShell, settings_with},
};

/// Returns the state `state` as `agent` reads it, or null when it gets none.
fn state_as(shell: &McpShell, agent: &Agent, state: &str) -> Value {
    match shell.ask(agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }) {
        Ok(AutomationResponse::State { value, .. }) => value,
        _ => Value::Null,
    }
}

/// Returns the names of the types in `exceptions`, which is the state `debug.exception-settings`, at which the program pauses.
fn breaking(exceptions: &Value) -> Vec<String> {
    let types = exceptions.pointer("/groups/0/types").and_then(Value::as_array).cloned().unwrap_or_default();
    let checked = types.iter().filter(|listed| listed.get("breaks") == Some(&json!(true)));
    checked.filter_map(|listed| listed.get("type").and_then(Value::as_str)).map(str::to_owned).collect()
}

/// Covers DEBUGRUN-064 to DEBUGRUN-069: with no permission on, an attached agent shows the window, checks a type, adds one, reads both, searches, and puts the
/// defaults back, through the commands and the states that a person has. What it chose stands in the settings file. Edit Conditions says that it does nothing.
#[test]
fn run_command_when_an_agent_uses_exception_settings_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    let shown = shell.run_as(&agent, "view.exception-settings", &[]);
    let checked = shell.run_as(&agent, "debug.set-exception-break", &[("type", "System.FormatException"), ("on", "true")]);
    let added = shell.run_as(&agent, "debug.add-exception", &[("type", "Shop.App.CartException")]);
    let refused = shell.run_as(&agent, "debug.set-exception-break", &[("type", "Shop.App.Unknown"), ("on", "true")]);
    let searched = shell.run_as(&agent, "exception-settings.search", &[("text", "cart")]);
    shell.settle();
    let (exceptions, window) = (state_as(&shell, &agent, "debug.exception-settings"), state_as(&shell, &agent, "exception-settings.window"));
    let is_kept = shell.wait_until(|waiting| waiting.home.on_disk().to_string().contains("Shop.App.CartException"));
    let conditions = shell.run_as(&agent, "exception-settings.edit-conditions", &[]);
    let restored = shell.run_as(&agent, "debug.restore-exception-defaults", &[]);
    let at_the_end = state_as(&shell, &agent, "debug.exception-settings");

    // Assert
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!([&shown, &checked, &added, &searched, &restored].into_iter().all(is_completed), "{shown:?} {checked:?} {added:?} {searched:?} {restored:?}");
    assert!(matches!(refused, Some(RunOutcome::Failed { .. })), "{refused:?}");
    assert!(matches!(conditions, Some(RunOutcome::NotImplemented { .. })), "{conditions:?}");
    assert_eq!(breaking(&exceptions), ["Shop.App.CartException", "System.FormatException"]);
    assert_eq!((window.get("search"), window.get("rowCount")), (Some(&json!("cart")), Some(&json!(2))), "{window}");
    assert!(is_kept, "DEBUGRUN-068: {}", shell.home.on_disk());
    assert_eq!(breaking(&at_the_end), Vec::<String>::new());
}

/// Covers DEBUGRUN-014 and DEBUGRUN-064: with the feature there, the row Debug > Windows > Exception Settings works and is not marked as not implemented.
#[test]
fn debug_menu_when_the_window_is_there_should_have_a_row_that_works() {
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
    let row = find(windows.get("items").or_else(|| windows.get("rows")).unwrap_or(&Value::Null), "command", "view.exception-settings");
    assert_eq!((row.get("isImplemented"), row.get("shortcut")), (Some(&json!(true)), Some(&json!("Ctrl+Alt+E"))), "{windows}");
}

/// Covers DEBUGRUN-003: the first debugging session has the window open, which was closed before.
#[test]
fn exception_settings_when_the_first_session_begins_should_be_open() {
    // Arrange
    let is_open = |shell: &DebugLimitsShell| {
        let windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
        windows.iter().any(|window| window.get("id") == Some(&json!("exception-settings")) && window.get("isOpen") == Some(&json!(true)))
    };
    let without_a_session = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let (in_a_session, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint").expect("the program pauses");

    // Assert
    assert_eq!((is_open(&without_a_session), is_open(&in_a_session)), (false, true));
}
