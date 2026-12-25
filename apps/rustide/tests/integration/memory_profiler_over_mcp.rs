//! Integration tests for the Memory Profiler as an attached agent runs and reads it, and for its row in the Debug menu (specs/debugger/memory-profiler.md;
//! AGENTS.md rules 61 and 62).

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use serde_json::{Value, json};

use crate::mcp_shell::{McpShell, settings_with};

/// Covers MEMPROF-002, MEMPROF-140 and MEMPROF-141: an attached agent opens the document and reads that no program is profiled.
#[test]
fn run_command_when_an_agent_opens_the_memory_profiler_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    let shown = shell.run_as(&agent, "debug.memory-profiler", &[]);
    shell.settle();
    let read = shell.ask(&agent, AutomationRequest::ReadState { state: "debug.memory-profiler".to_owned(), start: None, count: None });

    // Assert
    assert!(matches!(shown, Some(RunOutcome::Completed { .. })), "{shown:?}");
    let Ok(AutomationResponse::State { value, .. }) = read else { panic!("the state cannot be read: {read:?}") };
    assert!(value.get("document").is_some_and(Value::is_string) && value.get("message").is_some_and(Value::is_string), "{value}");
    assert_eq!(value.get("session"), Some(&Value::Null), "{value}");
}

/// Covers MEMPROF-004: Debug > Memory Profiler is there and works.
#[test]
fn debug_menu_when_the_memory_profiler_is_there_should_have_a_row_that_works() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");

    // Act
    let menus = shell.state("shell.menus");

    // Assert
    let find = |rows: &Value, field: &str, wanted: &str| {
        rows.as_array().and_then(|all| all.iter().find(|row| row.get(field) == Some(&json!(wanted)))).cloned().unwrap_or_default()
    };
    let debug = find(&menus, "label", "Debug");
    let row = find(debug.get("items").or_else(|| debug.get("rows")).unwrap_or(&Value::Null), "command", "debug.memory-profiler");
    assert_eq!((row.get("isImplemented"), row.get("label")), (Some(&json!(true)), Some(&json!("Memory Profiler"))), "{debug}");
}
