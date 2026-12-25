//! Behavior tests for Diagnostic Tools in a debugging session as an agent uses and reads it (specs/debugger/diagnostic-tools.md; AGENTS.md rules 61 to 63),
//! with a debugger that is a fake.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, INSIDE, OUTSIDE, failure, is_done};

/// The state that says what is collected.
const COLLECTED: &str = "debug.diagnostic-tools";

/// The state with the events.
const EVENTS: &str = "debug.diagnostic-events";

/// The permission that the commands need which change how the program runs.
const RUN_PROGRAMS: &str = "Run Programs";

/// Returns whether the window is open.
fn is_open(shell: &DebugLimitsShell) -> bool {
    let windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    windows.iter().any(|window| window.get("id") == Some(&json!("diagnostic-tools")) && window.get("isOpen") == Some(&json!(true)))
}

/// Returns the kinds of the events that an agent reads.
fn event_kinds(shell: &DebugLimitsShell) -> Vec<Value> {
    let events = shell.state_for(AGENT, EVENTS).get("events").and_then(Value::as_array).cloned().unwrap_or_default();
    events.iter().filter_map(|event| event.get("kind").cloned()).collect()
}

/// Covers DIAGTOOLS-001, DIAGTOOLS-140 and DIAGTOOLS-120: a session that a person starts opens the window, and an agent reads that the program stands still, at
/// which event, and later that the session has ended, when the window is gone again.
#[test]
fn state_when_a_session_pauses_and_ends_should_tell_an_agent_what_the_person_sees() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint").expect("the program pauses");

    // Act
    let (paused, was_open, kinds) = (shell.state_for(AGENT, COLLECTED), is_open(&shell), event_kinds(&shell));
    shell.run_as_a_person("debug.stop-debugging", &[]);
    let has_ended = shell.wait_until(|waiting| waiting.state(COLLECTED).get("collection") == Some(&json!("ended")));

    // Assert
    assert_eq!((paused.get("collection"), was_open), (Some(&json!("paused")), true), "{paused}");
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    assert!(has_ended, "{}", shell.state(COLLECTED));
    assert!(!is_open(&shell));
}

/// Covers DIAGTOOLS-065 with MCPOPTIONS-059: the event of a pause leads an agent to its place in the solution's folder, and to none outside of it.
#[test]
fn go_to_source_when_an_agent_asks_should_open_only_files_of_its_folders() {
    for (place, line, name, is_allowed) in [("work/Pier.cs", 6, INSIDE, true), ("elsewhere/Zebra.cs", 1, OUTSIDE, false)] {
        // Arrange
        let (shell, _program) = DebugLimitsShell::paused_at(place, line, "breakpoint").expect("the program pauses");
        let events = shell.state_for(AGENT, EVENTS);
        let number = events.get("events").and_then(|all| all.get(0)).and_then(|event| event.get("id")).map_or_default(Value::to_string);

        // Act
        let selected = shell.run_as_an_agent(&[], "diagnostic-tools.select-event", &[("event", &number)]);
        let outcome = shell.run_as_an_agent(&[], "diagnostic-tools.go-to-source", &[]);

        // Assert
        assert!(is_done(&selected), "{place}: {selected:?}");
        assert_eq!(is_done(&outcome), is_allowed, "{place}: {outcome:?}");
        assert!(!failure(&outcome).contains(name), "{place}: {outcome:?}");
    }
}

/// Covers DIAGTOOLS-006 and DIAGTOOLS-146: while the option is off, an agent that shows the window is asked like a person, and its Yes switches the option on.
#[test]
fn answer_question_when_an_agent_shows_the_window_while_it_is_off_should_switch_it_on() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let is_on = || {
        let settings = shell.state("options.settings").as_array().cloned().unwrap_or_default();
        settings.iter().find(|entry| entry.get("name") == Some(&json!("debug.diagnostic-tools"))).and_then(|entry| entry.get("value").cloned())
    };
    let at_first = is_on();
    let switched = [
        shell.run_as_a_person("tools.options", &[("page", "debugging.general")]),
        shell.run_as_a_person("options.set-value", &[("setting", "debug.diagnostic-tools"), ("value", "false")]),
        shell.run_as_a_person("options.accept", &[]),
    ];
    let before = is_on();

    // Act
    let shown = shell.run_as_an_agent(&[], "view.diagnostic-tools", &[]);
    let number = shell.state_for(AGENT, "shell.question").get("id").map_or_default(Value::to_string);
    let answered = shell.run_as_an_agent(&[], "window.answer-question", &[("question", &number), ("answer", "yes")]);

    // Assert
    assert_eq!((at_first, before), (Some(json!(true)), Some(json!(false))), "{switched:?}");
    assert!(matches!(shown, CommandOutcome::Asked { .. }), "{shown:?}");
    assert!(is_done(&answered), "{answered:?}");
    assert_eq!((is_on(), is_open(&shell)), (Some(json!(true)), true));
}

/// Covers DIAGTOOLS-147 and DIAGTOOLS-081: both commands need the permission Run Programs. With it Record CPU Profile says that it does nothing yet, and Take
/// Snapshot, which is implemented, fails because no program is debugged.
#[test]
fn take_snapshot_when_an_agent_asks_without_a_session_should_need_the_permission_and_fail() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");

    for command in ["diagnostic-tools.take-snapshot", "diagnostic-tools.record-cpu-profile"] {
        // Act
        let without = shell.run_as_an_agent(&[], command, &[]);
        let with = shell.run_as_an_agent(&[RUN_PROGRAMS], command, &[]);

        // Assert
        assert!(failure(&without).contains(RUN_PROGRAMS), "{command}: {without:?}");
        if command == "diagnostic-tools.take-snapshot" {
            assert!(!failure(&with).is_empty() && !failure(&with).contains(RUN_PROGRAMS), "{command}: {with:?}");
        } else {
            assert!(matches!(with, CommandOutcome::NotImplemented { .. }), "{command}: {with:?}");
        }
    }
}
