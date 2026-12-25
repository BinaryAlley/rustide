//! What the window has of a session, without the window: DIAGTOOLS-012 to DIAGTOOLS-061 and DIAGTOOLS-100 to DIAGTOOLS-121.

use std::time::Duration;

use rustide_commands::CommandOutcome;
use rustide_diagnostic_tools_window::{DiagnosticTool, DiagnosticTools, PauseKind, Resumption};
use serde_json::{Value, json};

use crate::diagnostic_shell::DiagnosticShell;

/// Returns the number that `value` is, or -1 for another value.
fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(-1.0)
}

/// Covers DIAGTOOLS-101, DIAGTOOLS-121: before the first session the window says that nothing was collected yet, and there is nothing to zoom or to read.
#[test]
fn state_when_there_was_no_session_should_say_that_nothing_was_collected() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");

    // Assert
    assert_eq!(shell.collected("/collection"), "notStarted");
    assert!(shell.collected("/message").as_str().is_some_and(|message| message.contains("collected")));
    assert_eq!(shell.collected("/memory/newestMegabytes"), Value::Null);
    assert_eq!(shell.window("/sessionText"), Value::Null);
    for command in ["diagnostic-tools.zoom-in", "diagnostic-tools.zoom-out", "diagnostic-tools.reset-view", "diagnostic-tools.zoom-to-selection"] {
        assert!(!shell.is_enabled(command), "{command}");
    }
    assert!(matches!(shell.run("diagnostic-tools.select-time", &[("start", "0"), ("end", "5")]), CommandOutcome::Failed { .. }));
}

/// Covers DIAGTOOLS-020, DIAGTOOLS-041, DIAGTOOLS-042, DIAGTOOLS-045, DIAGTOOLS-121: the newest values and the scales can be read; the scale of memory is
/// the largest value and a tenth, and that of the processor always 100.
#[test]
fn state_when_values_came_should_have_the_newest_and_the_scales() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.collect(DiagnosticTools::begin_session);
    assert_eq!(shell.collected("/memory/scale"), 100, "before the first value");

    // Act
    shell.collect(|tools, context| {
        tools.add_memory(Duration::from_millis(100), 240 * 1024 * 1024, context);
        tools.add_memory(Duration::from_millis(320), 120 * 1024 * 1024, context);
        tools.add_processor_share(Duration::from_millis(320), 4.0, context);
        tools.add_collection(Duration::from_millis(300), 2, context);
    });

    // Assert
    assert_eq!(shell.collected("/collection"), "running");
    assert_eq!(shell.collected("/memory/scale"), 264);
    assert!((number(&shell.collected("/memory/newestMegabytes")) - 120.0).abs() < 0.01);
    assert!((number(&shell.collected("/processor/newestPercent")) - 4.0).abs() < 0.01);
    assert_eq!(shell.collected("/processor/scale"), 100);
    assert_eq!(shell.collected("/collectionCount"), 1);
    assert_eq!(shell.collected("/sessionMilliseconds"), 320);
}

/// Covers DIAGTOOLS-026, DIAGTOOLS-027, DIAGTOOLS-012: the buttons zoom, Reset View is dimmed while there is nothing to reset, and one click is enough.
#[test]
fn zoom_commands_when_run_should_change_the_view_and_reset_it() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(20_000);
    let length = || number(&shell.collected("/view/endMilliseconds")) - number(&shell.collected("/view/startMilliseconds"));
    let before = length();
    assert!(!shell.is_enabled("diagnostic-tools.reset-view"));

    // Act
    let zoomed = shell.run("diagnostic-tools.zoom-in", &[]);

    // Assert
    assert_eq!(zoomed, CommandOutcome::Completed);
    assert!((length() - before / 2.0).abs() < 2.0);
    assert_eq!(shell.collected("/view/isFollowing"), false);

    // Act
    shell.run("diagnostic-tools.select-time", &[("start", "1000"), ("end", "2000")]);
    shell.run("diagnostic-tools.reset-view", &[]);

    // Assert
    assert!((length() - before).abs() < 2.0);
    assert_eq!(shell.collected("/view/isFollowing"), true);
    assert_eq!(shell.collected("/selection"), Value::Null);
    assert!(!shell.is_enabled("diagnostic-tools.reset-view"));
}

/// Covers DIAGTOOLS-015, DIAGTOOLS-028, DIAGTOOLS-030, DIAGTOOLS-032, DIAGTOOLS-120: a stretch is selected by its ends in either order, the line says how
/// long it is, the view stands still, and the stretch can fill it.
#[test]
fn select_time_when_given_two_ends_should_select_the_stretch() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(25_000);

    // Act
    let selected = shell.run("diagnostic-tools.select-time", &[("start", "9000"), ("end", "2000")]);
    shell.collect(|tools, context| tools.advance(Duration::from_secs(90), context));

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 2_000, "endMilliseconds": 9_000 }));
    assert_eq!(shell.window("/sessionText"), "Diagnostics session: 1:30 minutes (7.000 s selected)");
    assert_eq!(shell.collected("/view/startMilliseconds"), 0);

    // Act
    shell.run("diagnostic-tools.zoom-to-selection", &[]);

    // Assert
    assert_eq!(shell.collected("/view/startMilliseconds"), 2_000);
    assert_eq!(shell.collected("/view/endMilliseconds"), 9_000);
}

/// Covers DIAGTOOLS-120: ends that are missing, no numbers or not in the session are refused or cut to the session, and nothing else changes.
#[test]
fn select_time_when_given_nonsense_should_refuse() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);

    for pairs in [&[("start", "1")][..], &[("end", "1")], &[("start", "x"), ("end", "2")], &[("start", "NaN"), ("end", "2")], &[("start", "3"), ("end", "3")]] {
        // Act
        let outcome = shell.run("diagnostic-tools.select-time", pairs);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{pairs:?}");
        assert_eq!(shell.collected("/selection"), Value::Null);
    }

    // Act
    shell.run("diagnostic-tools.select-time", &[("start", "-50"), ("end", "1e300")]);

    // Assert
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 0, "endMilliseconds": 5_000 }));
}

/// Covers DIAGTOOLS-025: scrolled away from the end the view stands still, and at the end it follows again.
#[test]
fn scroll_to_when_run_should_stand_still_and_follow_again_at_the_end() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(20_000);
    assert_eq!(shell.window("/hasScrollBar"), false);
    shell.collect(|tools, context| tools.advance(Duration::from_secs(100), context));
    assert_eq!(shell.window("/hasScrollBar"), true);

    // Act
    shell.run("diagnostic-tools.scroll-to", &[("start", "3000")]);

    // Assert
    assert_eq!(shell.collected("/view/startMilliseconds"), 3_000);
    assert_eq!(shell.collected("/view/isFollowing"), false);

    // Act
    shell.run("diagnostic-tools.scroll-to", &[("start", "100000")]);

    // Assert
    assert_eq!(shell.collected("/view/isFollowing"), true);
}

/// Covers DIAGTOOLS-033, DIAGTOOLS-133: a pause selects the time since the last Continue, steps move its end, and Continue drops it and follows again.
#[test]
fn pause_when_the_program_ran_should_select_what_it_ran() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(4_000);

    // Act
    shell.pause(5_000, PauseKind::Breakpoint, 20);

    // Assert
    assert_eq!(shell.collected("/collection"), "paused");
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 0, "endMilliseconds": 5_000 }));

    // Act
    shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));

    // Assert
    assert_eq!(shell.collected("/selection"), Value::Null);
    assert_eq!(shell.collected("/view/isFollowing"), true);

    // Act
    shell.pause(6_000, PauseKind::Requested, 30);
    shell.collect(|tools, context| tools.go_on(Resumption::Step, context));
    let while_stepping = shell.collected("/selection");
    shell.pause(6_100, PauseKind::Step, 31);

    // Assert
    assert_eq!(while_stepping, json!({ "startMilliseconds": 5_000, "endMilliseconds": 6_000 }));
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 5_000, "endMilliseconds": 6_100 }));
}

/// Covers DIAGTOOLS-133: what the user selected stays when the program goes on.
#[test]
fn go_on_when_the_user_selected_something_should_keep_it() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(4_000);
    shell.pause(5_000, PauseKind::Breakpoint, 20);
    shell.run("diagnostic-tools.select-time", &[("start", "1000"), ("end", "2000")]);

    // Act
    shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));

    // Assert
    assert_eq!(shell.collected("/selection/startMilliseconds"), 1_000);
}

/// Covers DIAGTOOLS-100, DIAGTOOLS-061, DIAGTOOLS-102: after the end the whole session is in the view and can be zoomed; the next one begins at 0 with the
/// first scale and nothing selected, in the same tab.
#[test]
fn end_session_when_called_should_keep_the_data_until_the_next_one() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(100_000);
    shell.run("diagnostic-tools.show-events", &[]);

    // Act
    shell.collect(DiagnosticTools::end_session);

    // Assert
    assert_eq!(shell.collected("/collection"), "ended");
    assert_eq!(shell.collected("/view/startMilliseconds"), 0);
    assert_eq!(shell.collected("/view/endMilliseconds"), 100_000);
    assert_eq!(shell.run("diagnostic-tools.zoom-in", &[]), CommandOutcome::Completed);
    shell.run("diagnostic-tools.select-time", &[("start", "0"), ("end", "2000")]);

    // Act
    shell.collect(DiagnosticTools::begin_session);

    // Assert
    assert_eq!(shell.collected("/collection"), "running");
    assert_eq!(shell.collected("/sessionMilliseconds"), 0);
    assert_eq!(shell.collected("/selection"), Value::Null);
    assert_eq!(shell.collected("/memory/newestMegabytes"), Value::Null);
    assert_eq!(shell.collected("/view/isFollowing"), true);
    assert_eq!(shell.window("/selectedTab"), "events");
}

/// Covers DIAGTOOLS-020: what comes before the first session or after the end changes nothing.
#[test]
fn add_memory_when_no_session_runs_should_change_nothing() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");

    // Act
    shell.collect(|tools, context| tools.add_memory(Duration::from_secs(1), 1, context));

    // Assert
    assert_eq!(shell.collected("/collection"), "notStarted");
    assert_eq!(shell.collected("/memory/valueCount"), 0);

    // Act
    shell.run_session(1_000);
    shell.collect(DiagnosticTools::end_session);
    shell.collect(|tools, context| tools.add_memory(Duration::from_secs(9), 1, context));

    // Assert
    assert_eq!(shell.collected("/sessionMilliseconds"), 1_000);
}

/// Covers DIAGTOOLS-008: a tool that cannot collect says why, and the other one goes on.
#[test]
fn cannot_collect_when_told_should_say_why_at_that_graph_only() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);

    // Act
    shell.collect(|tools, context| tools.cannot_collect(DiagnosticTool::CpuUsage, "The system does not say.", context));

    // Assert
    assert_eq!(shell.collected("/processor/problem"), "The system does not say.");
    assert_eq!(shell.collected("/memory/problem"), Value::Null);
}

/// Covers DIAGTOOLS-013, DIAGTOOLS-016: a tool that is switched off keeps its graph until the next session, which a bar says that can be closed; switching
/// it on again takes the bar away.
#[test]
fn toggle_tool_when_run_should_count_from_the_next_session_on() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    let graphs = || shell.window("/graphs").as_array().map_or(0, Vec::len);
    assert_eq!((shell.window("/information"), graphs()), (Value::Null, 3));

    // Act
    shell.run("diagnostic-tools.toggle-cpu-usage", &[]);

    // Assert
    assert!(shell.window("/information").as_str().is_some_and(|text| text.contains("next")));
    assert_eq!(graphs(), 3);

    // Act
    shell.run("diagnostic-tools.toggle-cpu-usage", &[]);

    // Assert
    assert_eq!(shell.window("/information"), Value::Null);

    // Act
    shell.run("diagnostic-tools.toggle-cpu-usage", &[]);
    shell.run("diagnostic-tools.close-information", &[]);

    // Assert
    assert_eq!(shell.window("/information"), Value::Null);

    // Act
    shell.run_session(1_000);

    // Assert
    assert_eq!(graphs(), 2);
    assert_eq!(shell.collected("/processor/isCollected"), false);
    assert_eq!(shell.collected("/processor/valueCount"), 0);
    assert!(!shell.context.read(|app| shell.tools.read(app).collects(DiagnosticTool::CpuUsage)));
}

/// Covers DIAGTOOLS-013, DIAGTOOLS-060 (AGENTS.md rule 30): what a later stage brings is there and marked as not implemented.
#[test]
fn later_commands_when_run_should_say_that_they_are_not_implemented() {
    let shell = DiagnosticShell::new().expect("the shell opens");
    for command in [
        "diagnostic-tools.toggle-counters",
        "diagnostic-tools.settings",
        "diagnostic-tools.show-output",
        "diagnostic-tools.show-counters",
        "diagnostic-tools.show-memory-usage",
        "diagnostic-tools.show-cpu-usage",
        "diagnostic-tools.take-snapshot",
        "diagnostic-tools.record-cpu-profile",
    ] {
        assert!(matches!(shell.run(command, &[]), CommandOutcome::NotImplemented { .. }), "{command}");
    }
}

/// Covers DIAGTOOLS-040, DIAGTOOLS-120: each graph is folded away and back by its name, and another name is refused.
#[test]
fn toggle_graph_when_run_should_fold_the_graph() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    assert_eq!(shell.window("/graphs/1"), json!({ "graph": "memory", "heading": "Process Memory (MB)", "isFolded": false }));

    // Act
    shell.run("diagnostic-tools.toggle-graph", &[("graph", "memory")]);

    // Assert
    assert_eq!(shell.window("/graphs/1/isFolded"), true);
    assert!(matches!(shell.run("diagnostic-tools.toggle-graph", &[("graph", "disk")]), CommandOutcome::Failed { .. }));
}

/// Covers DIAGTOOLS-121: the values are read in parts, those of the selection when there is one.
#[test]
fn memory_state_when_read_in_parts_should_hold_that_part() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(10_000);

    // Act
    let part = shell.part("debug.diagnostic-memory", 2, 3);

    // Assert
    assert_eq!(part.get("valueCount"), Some(&json!(41)));
    assert_eq!(part.get("firstValue"), Some(&json!(2)));
    assert_eq!(part.pointer("/values/0"), Some(&json!({ "milliseconds": 500, "lowest": 100.0, "highest": 100.0 })));
    assert_eq!(part.get("values").and_then(Value::as_array).map(Vec::len), Some(3));

    // Act
    shell.run("diagnostic-tools.select-time", &[("start", "0"), ("end", "1000")]);

    // Assert
    assert_eq!(shell.part("debug.diagnostic-processor", 0, 200).get("valueCount"), Some(&json!(5)));
}

/// Covers DIAGTOOLS-013: a tool that a session does not have has no tab in it, beside no graph.
#[test]
fn tabs_when_a_tool_is_switched_off_should_leave_its_tab_out() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let has_tab = |opened: &DiagnosticShell| opened.window("/tabs").to_string().contains("Memory Usage");
    shell.run_session(1_000);
    let before = has_tab(&shell);

    // Act
    shell.run("diagnostic-tools.toggle-memory-usage", &[]);
    shell.run_session(1_000);

    // Assert
    assert_eq!((before, has_tab(&shell)), (true, false));
}
