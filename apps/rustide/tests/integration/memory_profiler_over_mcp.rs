//! Integration tests for the Memory Profiler as an attached agent runs and reads it, and for its row in the Debug menu (specs/debugger/memory-profiler.md;
//! AGENTS.md rules 61 and 62).

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use serde_json::{Value, json};

use crate::mcp_shell::{McpShell, refused_for, settings_with};

/// Covers MEMPROF-002, MEMPROF-140 and MEMPROF-141: an attached agent with Read Program Output opens the document and reads that no program is profiled.
#[test]
fn run_command_when_an_agent_opens_the_memory_profiler_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Read Program Output"])).expect("the app starts");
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

/// Covers MEMPROF-062, MEMPROF-140 and MEMPROF-141: an attached agent with Read Program Output filters the list of programs and reads its rows in parts. Which
/// programs run on the computer is not known, so the filter is a text that none has.
#[test]
fn read_state_when_an_agent_filters_the_programs_should_have_the_rows_that_a_person_sees() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Read Program Output"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    shell.run_as(&agent, "debug.memory-profiler", &[]);
    let read = |state: &str, count| {
        let request = AutomationRequest::ReadState { state: state.to_owned(), start: None, count };
        let Ok(AutomationResponse::State { value, .. }) = shell.ask(&agent, request) else { return Value::Null };
        value
    };

    // Act
    let filtered = shell.run_as(&agent, "memory-profiler.filter", &[("text", "no program is called this")]);
    shell.settle();
    let (state, rows) = (read("debug.memory-profiler", None), read("memory-profiler.rows", Some(5)));

    // Assert
    assert!(matches!(filtered, Some(RunOutcome::Completed { .. })), "{filtered:?}");
    assert_eq!(state.pointer("/table/filter"), Some(&json!("no program is called this")), "{state}");
    assert_eq!((rows.get("table"), rows.get("rowCount"), rows.get("rows")), (Some(&json!("programs")), Some(&json!(0)), Some(&json!([]))), "{rows}");
}

/// Covers MEMPROF-143 with MCPOPTIONS-040 and MCPOPTIONS-044: the user switches Read Program Output off and on while an agent is attached. From the next read
/// on both states are withheld as a whole, and read again. The messages leave out what was read, because it names the programs of this computer.
#[test]
fn read_state_when_the_user_switches_the_permission_should_withhold_the_running_programs() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Read Program Output"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    shell.run_as(&agent, "debug.memory-profiler", &[]);
    shell.settle();
    let is_withheld = || {
        ["debug.memory-profiler", "memory-profiler.rows"].map(|state| {
            let read = shell.ask(&agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None });
            let Ok(AutomationResponse::State { value, .. }) = read else { return None };
            let is_named = value.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains("Read Program Output"));
            Some(is_named && value.as_object().is_some_and(|fields| fields.len() == 1))
        })
    };

    // Act
    let at_first = is_withheld();
    shell.switch("mcp.allow-read-program-contents", false);
    let while_off = is_withheld();
    let filtered = shell.run_as(&agent, "memory-profiler.filter", &[("text", "a")]);
    shell.switch("mcp.allow-read-program-contents", true);
    let while_on = is_withheld();

    // Assert
    assert_eq!((at_first, while_off, while_on), ([Some(false); 2], [Some(true); 2], [Some(false); 2]));
    assert_eq!(filtered, Some(refused_for("Read Program Output")));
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
