//! An integration test of where a pause at an exception is listed, with the debug service and a debugger that answers by itself
//! (specs/debugger/diagnostic-tools.md, DIAGTOOLS-071).

use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use serde_json::json;

use crate::diagnostic_shell::{DiagnosticShell, ORDERS, launch_of};

/// Covers DIAGTOOLS-071 and DEBUGRUN-126: at an exception that code without a source threw, the place is the newest call that has a source. At another pause
/// such code has no place.
#[test]
fn events_when_code_without_a_source_is_the_newest_should_name_the_call_only_at_an_exception() {
    for (reason, expected) in [("exception", "Stop at Exception: Orders.cs line 18"), ("pause", "Break All")] {
        // Arrange
        let shell = DiagnosticShell::new().expect("the shell opens");
        let fake_adapter = FakeDebugAdapter::answering();
        let source = json!({"name": "Orders.cs", "path": ORDERS});
        fake_adapter.set_frames(vec![
            json!({"id": 1, "name": "Parse()", "line": 0, "column": 0, "moduleId": "framework"}),
            json!({"id": 2, "name": "Total()", "line": 18, "column": 9, "moduleId": "shop", "source": source}),
        ]);
        shell.begin_debugging(launch_of("Shop.App.dll", Vec::new()), Box::new(fake_adapter.connector())).expect("the session begins");
        let program = fake_adapter.next_program().expect("the debugger is started");
        let is_running = shell.wait_until(|waiting| waiting.state("debug.session", "/state") == "running");

        // Act
        program.pause(reason);
        let is_listed = shell.wait_until(|waiting| !waiting.events().is_empty());
        shell.work_for_a_while();

        // Assert
        assert_eq!((is_running, is_listed, shell.events()), (true, true, vec![expected.to_owned()]), "{reason}");
    }
}
