//! Behavior tests for Diagnostic Tools in a debugging session with a debugger that is a fake (specs/debugger/diagnostic-tools.md, DIAGTOOLS-140 to
//! DIAGTOOLS-146).

use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_user_interface::DebugService;
use serde_json::{Value, json};

use crate::diagnostic_shell::{DiagnosticShell, launch_of};

/// The file that the program stands in when it pauses, which does not exist.
const ORDERS: &str = if cfg!(windows) { "C:/shop/Orders.cs" } else { "/shop/Orders.cs" };

/// Sets up the shell with a program that runs under `fake_adapter`.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn running(fake_adapter: &FakeDebugAdapter) -> Result<(DiagnosticShell, FakeDebuggedProgram), String> {
    let shell = DiagnosticShell::new()?;
    shell.begin_debugging(launch_of("Shop.App.dll", Vec::new()), Box::new(fake_adapter.connector()))?;
    if !shell.wait_until(|waiting| waiting.state("debug.session", "/state") == "running") {
        return Err(format!("the program does not run: {}", shell.state("debug.session", "")));
    }
    let program = fake_adapter.next_program().ok_or("the debugger that was started has no program")?;
    Ok((shell, program))
}

/// Covers DIAGTOOLS-140 and DIAGTOOLS-072: the event of a pause gets the place that the debugger tells afterwards, and the next pause gets its own.
#[test]
fn pause_when_the_debugger_tells_the_place_later_should_add_it_to_the_event() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let stand_at = |line: u32| {
        let source = json!({ "name": "Orders.cs", "path": ORDERS });
        fake_adapter.set_frames(vec![json!({ "id": 1, "name": "Shop.Orders.Add()", "line": line, "column": 1, "source": source })]);
    };
    stand_at(20);
    let (shell, program) = running(&fake_adapter).expect("the program runs");

    // Act
    program.pause("breakpoint");

    // Assert
    assert!(shell.wait_until(|waiting| waiting.events() == ["Breakpoint: Orders.cs line 20"]), "{:?}", shell.events());
    assert_eq!(shell.collected("/collection"), "paused");

    // Act
    stand_at(31);
    shell.debug(DebugService::resume).expect("the program can go on");
    let runs = shell.wait_until(|waiting| waiting.collected("/collection") == "running");
    program.pause("step");

    // Assert
    assert!(runs, "{}", shell.collected(""));
    // The pause selects what ran since the program went on, so only its own event is listed until the selection is dropped.
    assert!(shell.wait_until(|waiting| waiting.events() == ["Step: Orders.cs line 31"]), "{:?}", shell.events());
    shell.run("diagnostic-tools.reset-view", &[]);
    assert_eq!(shell.events(), ["Breakpoint: Orders.cs line 20", "Step: Orders.cs line 31"]);
}

/// Covers DIAGTOOLS-140 with DEBUGRUN-056: a pause of which no thread is known has no place, and gets it when the debugger tells of a thread during it.
#[test]
fn pause_when_its_thread_becomes_known_later_should_get_its_place_then() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let source = json!({ "name": "Orders.cs", "path": ORDERS });
    fake_adapter.set_frames(vec![json!({ "id": 1, "name": "Shop.Orders.Add()", "line": 20, "column": 1, "source": source })]);
    let (shell, program) = running(&fake_adapter).expect("the program runs");
    program.report("thread", json!({ "reason": "exited", "threadId": 1 }));

    // Act
    program.report("stopped", json!({ "reason": "breakpoint", "allThreadsStopped": true }));
    let is_listed = shell.wait_until(|waiting| waiting.events() == ["Breakpoint"]);
    program.report("thread", json!({ "reason": "started", "threadId": 1 }));
    let has_place = shell.wait_until(|waiting| waiting.events() == ["Breakpoint: Orders.cs line 20"]);

    // Assert
    assert!(is_listed && has_place, "listed: {is_listed}, {:?}", shell.events());
}

/// Covers DIAGTOOLS-143, DIAGTOOLS-102 and DIAGTOOLS-120: what the program writes is listed, its end ends the session with everything still there, and the next
/// session begins at 0 without it.
#[test]
fn session_when_the_program_writes_and_ends_should_keep_it_until_the_next_one() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let (shell, program) = running(&fake_adapter).expect("the program runs");

    // Act
    program.write("stdout", "3 items\n");
    program.exit(0);
    let has_ended = shell.wait_until(|waiting| waiting.collected("/collection") == "ended");

    // Assert
    assert!(has_ended, "{}", shell.collected(""));
    assert_eq!(shell.events(), ["Output: 3 items"]);

    // Act
    shell.begin_debugging(launch_of("Shop.App.dll", Vec::new()), Box::new(fake_adapter.connector())).expect("another session begins");
    let runs = shell.wait_until(|waiting| waiting.collected("/collection") == "running");

    // Assert
    assert!(runs, "{}", shell.collected(""));
    assert_eq!((shell.events(), shell.collected("/selection")), (Vec::new(), Value::Null));
}
