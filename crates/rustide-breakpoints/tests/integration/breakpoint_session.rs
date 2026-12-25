//! Integration tests for breakpoints during a debugging session, with a fake debugger (BREAKPOINT-004, BREAKPOINT-013, BREAKPOINT-056).

use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::Modifiers;
use rustide_debug_adapter::{LaunchRequest, fixtures::FakeDebugAdapter};
use rustide_user_interface::{DebugService, DebugStart, fixtures::expect_other_threads};
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, draw, painted_count};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Longer than the pointer has to rest until the bar opens.
const BAR_WAIT: Duration = Duration::from_secs(2);

/// Begins a session with `fake_adapter` in `shell`.
pub(crate) fn begin(shell: &BreakpointsShell, fake_adapter: &FakeDebugAdapter) -> Result<(), String> {
    expect_other_threads(&shell.context);
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect: Box::new(fake_adapter.connector()) };
    let began = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.begin(start, context)));
    began.map_err(|error| error.to_string())
}

/// Lets `shell` work until the first breakpoint has `value` in the field `field`, and returns whether that happened in time.
fn wait_for(shell: &BreakpointsShell, field: &str, value: &Value) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        if shell.breakpoints().first().and_then(|entry| entry.get(field)) == Some(value) {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Covers BREAKPOINT-004 and BREAKPOINT-056: a breakpoint is bound in a session, its hits are counted, and after the session it is as before.
#[test]
fn state_when_the_program_pauses_at_a_breakpoint_should_tell_the_binding_and_the_hits() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let cart = shell.cart();
    shell.run_at("debug.set-breakpoint", &cart, 5);
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames(vec![json!({ "id": 1, "name": "Shop.Cart.Add()", "line": 5, "column": 9, "source": { "name": "Cart.cs", "path": cart } })]);

    // Act
    begin(&shell, &fake_adapter).expect("the session begins");
    let is_bound = wait_for(&shell, "binding", &json!("bound"));
    let program = fake_adapter.next_program().expect("the debugger was started");
    program.pause("breakpoint");
    let is_hit = wait_for(&shell, "hits", &json!(1));
    program.exit(0);
    let has_ended = wait_for(&shell, "binding", &json!("none"));

    // Assert
    assert_eq!((is_bound, is_hit, has_ended), (true, true, true), "state: {:?}", shell.breakpoints());
    assert_eq!(shell.breakpoints().first().and_then(|entry| entry.get("hits")), Some(&json!(0)));
}

/// Covers BREAKPOINT-060 and BREAKPOINT-063: in a session the Breakpoints window says how often the program paused at a breakpoint, and sorts by that number.
#[test]
fn rows_when_the_program_pauses_at_a_breakpoint_should_tell_and_sort_by_the_hits() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let cart = shell.cart();
    for line in [5, 7] {
        shell.run_at("debug.set-breakpoint", &cart, line);
    }
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames(vec![json!({ "id": 1, "name": "Shop.Cart.Add()", "line": 5, "column": 9, "source": { "name": "Cart.cs", "path": cart } })]);

    // Act
    begin(&shell, &fake_adapter).expect("the session begins");
    let is_bound = wait_for(&shell, "binding", &json!("bound"));
    fake_adapter.next_program().expect("the debugger was started").pause("breakpoint");
    let is_hit = wait_for(&shell, "hits", &json!(1));
    shell.run("breakpoints.sort", &[("column", "hit-count"), ("direction", "down")]);
    let rows = shell.state("breakpoints.window");

    // Assert
    assert_eq!((is_bound, is_hit), (true, true), "state: {:?}", shell.breakpoints());
    let hits = |row: usize| rows.pointer(&format!("/rows/{row}/texts/hit-count")).and_then(Value::as_str).map(str::to_owned);
    assert_eq!(hits(0).as_deref(), Some("break always (currently 1)"));
    assert_eq!(hits(1).as_deref(), Some("break always (currently 0)"));
}

/// Covers BREAKPOINT-013: a breakpoint that the debugger does not bind says why, and its statement has no red fill.
#[test]
fn marks_when_the_debugger_does_not_bind_a_breakpoint_should_say_why_and_have_no_fill() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("setBreakpoints", "no such source");

    // Act
    begin(&shell, &fake_adapter).expect("the session begins");
    let is_not_bound = wait_for(&shell, "binding", &json!("notBound"));
    draw(&mut window);
    let on_the_ring = window.debug_bounds("editor-mark-icon-5").map_or_default(|bounds| bounds.center());
    window.simulate_mouse_move(on_the_ring, None, Modifiers::none());
    shell.context.executor().advance_clock(BAR_WAIT);
    draw(&mut window);

    // Assert
    assert!(is_not_bound, "state: {:?}", shell.breakpoints());
    let reason = shell.breakpoints().first().and_then(|entry| entry.get("reason")).and_then(Value::as_str).map(str::to_owned);
    assert!(reason.as_ref().is_some_and(|said| said.contains("no such source")), "reason: {reason:?}");
    assert_eq!(painted_count(&mut window, |colors| colors.breakpoint_fill), 0);
    assert!(window.debug_bounds("editor-mark-icon-5").is_some());
    assert!(window.debug_bounds("breakpoint-bar-line-1").is_some(), "the bar has the reason below the place");
}
