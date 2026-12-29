//! The behavior test of AGENTS.md rule 62 for the Memory Profiler (specs/debugger/memory-profiler.md): once the user has turned the permissions on by hand, an
//! agent takes a snapshot of the program that it debugs and looks into it, through MCP alone, against a real workbench. The debugger and the computer are
//! fakes, so no real process is touched.

use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep};
use serde_json::{Value, json};

use crate::debugging_session_over_mcp::{DebuggingAgent, RUN_PROGRAMS_SETTING};

/// The setting of the permission Read Program Output.
const READ_SETTING: &str = "mcp.allow-read-program-contents";

/// Returns what stands at `pointer` in the state `debug.memory-profiler`, as the agent reads it.
fn told(agent: &DebuggingAgent, pointer: &str) -> Value {
    agent.call("state_debug_memory-profiler").0.pointer(pointer).cloned().unwrap_or_default()
}

/// Returns the rows of the table in view, as the agent reads them.
fn rows(agent: &DebuggingAgent) -> Vec<Value> {
    agent.call("state_memory-profiler_rows").0.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the name of the row whose field `field` is `value`, for a command.
fn row_with(agent: &DebuggingAgent, field: &str, value: &str) -> Value {
    rows(agent).iter().find(|row| row.get(field) == Some(&json!(value))).and_then(|row| row.get("row")).cloned().unwrap_or_default()
}

/// Covers DIAGTOOLS-081, MEMPROF-004, MEMPROF-050 to MEMPROF-058, MEMPROF-140 and MEMPROF-141 through MCP: an agent debugs a program, takes a snapshot with
/// Take Snapshot of Diagnostic Tools, opens the snapshot, one of its types and one object of that, and reads what holds it.
#[test]
fn serve_mcp_when_an_agent_profiles_the_debugged_program_should_let_it_look_into_a_snapshot() {
    // Arrange
    let agent = DebuggingAgent::with_permissions_on(&[RUN_PROGRAMS_SETTING, READ_SETTING]).expect("the agent can be set up");
    let (_, _program) = agent.start_debugging().expect("the session starts");
    let process_id = agent.session().get("processId").and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok()).unwrap_or_default();
    agent.computer.add_program(process_id, "Zeta", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));

    // Act
    let taken = agent.call("command_diagnostic-tools_take-snapshot");
    let is_taken = agent.wait_until(|waiting| told(waiting, "/snapshots/0/state") == "complete");
    let snapshot = told(&agent, "/snapshots/0/snapshot").to_string();
    let opened = agent.call_with("command_memory-profiler_open-snapshot", &json!({ "snapshot": snapshot }));
    let types = agent.call("command_memory-profiler_show-types");
    let has_types = agent.wait_until(|waiting| !row_with(waiting, "full-name", "Shop.Order[]").is_null());
    let type_row = row_with(&agent, "full-name", "Shop.Order[]");
    let of_type = agent.call_with("command_memory-profiler_open-type", &json!({ "row": type_row }));
    let has_objects = agent.wait_until(|waiting| !row_with(waiting, "address", "0x3000").is_null());
    let object_row = row_with(&agent, "address", "0x3000");
    let of_object = agent.call_with("command_memory-profiler_open-object", &json!({ "row": object_row }));
    let is_found = agent.wait_until(|waiting| told(waiting, "/holding/state") == "found");

    // Assert
    for (name, (result, is_error)) in [("take", taken), ("open", opened), ("types", types), ("type", of_type), ("object", of_object)] {
        assert!(!is_error, "{name}: {result}");
    }
    assert_eq!([is_taken, has_types, has_objects, is_found], [true; 4], "{}", told(&agent, ""));
    assert_eq!((told(&agent, "/view"), told(&agent, "/subject/address")), (json!("what-holds-it"), json!("0x3000")));
    let ways = told(&agent, "/holding/ways").as_array().map(Vec::len);
    assert_eq!((ways, rows(&agent).iter().filter(|row| row.get("root").is_some()).count()), (Some(2), 2), "{:?}", rows(&agent));
}
