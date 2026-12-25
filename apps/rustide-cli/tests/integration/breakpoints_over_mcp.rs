//! The behavior test of AGENTS.md rule 62 for breakpoints: an agent sets, disables and removes them and reads them through MCP alone, in a real workbench
//! (specs/debugger/breakpoints.md).

use std::fs;

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_user_interface::fixtures::{expect_other_threads, with_mcp_on};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// The source file of the test, whose method has one statement, on line 5.
const CART: &str = "class Cart\n{\n    void Add()\n    {\n        Count();\n    }\n}\n";

/// Covers BREAKPOINT-050, BREAKPOINT-052, BREAKPOINT-054 and BREAKPOINT-056: through MCP an agent sets a breakpoint in a file of the solution, disables and
/// removes it without a permission, and reads the list; what changes every breakpoint is refused with the name of the permission.
#[test]
fn serve_mcp_when_an_agent_sets_and_changes_a_breakpoint_should_follow_and_list_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, cart) = (folder.path().join("Shop.slnx"), folder.path().join("Cart.cs"));
    fs::write(&cart, CART).expect("the file can be written");
    fs::write(&solution, "<Solution />").expect("the solution can be written");
    let host = FakeHostProgram::reporting_programs(&[]).expect("the program can be written");
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let debugger = FakeDebugAdapter::answering();
    let workbench = context
        .update(|app| Workbench::create_with_debugger(app, host.launch_options(), git_that_reads_nothing(), debugger.connector()))
        .expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let place = json!({ "file": cart, "line": "5" });
    let first = || call("state_debug_breakpoints", &json!({})).0.pointer("/breakpoints/0").cloned().unwrap_or_default();

    // Act
    let set = call("command_debug_set-breakpoint", &place);
    let after_setting = first();
    let refusals = ["command_debug_delete-all-breakpoints", "command_debug_disable-all-breakpoints"].map(|name| call(name, &json!({})));
    let disabled = call("command_debug_disable-breakpoint", &place);
    let after_disabling = first();
    let removed = call("command_debug_remove-breakpoint", &place);
    let after_removing = first();

    // Assert
    assert!(!set.1 && !disabled.1 && !removed.1, "{set:?} {disabled:?} {removed:?}");
    let fields = |entry: &Value| ["line", "character", "isEnabled"].map(|name| entry.get(name).cloned().unwrap_or_default());
    assert_eq!(fields(&after_setting), [json!(5), json!(9), json!(true)]);
    assert!(refusals.iter().all(|refusal| is_refused(Some(refusal), "Run Programs")), "{refusals:?}");
    assert_eq!(fields(&after_disabling), [json!(5), json!(9), json!(false)]);
    assert_eq!(after_removing, Value::Null);
}
