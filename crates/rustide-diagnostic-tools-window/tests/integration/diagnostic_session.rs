//! What the window has of a session, without the window: DIAGTOOLS-012 to DIAGTOOLS-061 and DIAGTOOLS-100 to DIAGTOOLS-121.

use std::{cell::Cell, rc::Rc, time::Duration};

use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_diagnostic_tools_window::{DiagnosticTool, DiagnosticTools, EventPlace, Pause, PauseKind, Resumption};
use rustide_user_interface::{CommandDispatcher, CommandHandler, OutputService, Setting, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::diagnostic_shell::{DiagnosticShell, texts};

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

/// Covers DIAGTOOLS-025 (AGENTS.md rule 30): before the first session, and while the data of the last one is hidden, there is nothing to scroll, which the
/// command says. After the end of a session it scrolls.
#[test]
fn scroll_to_when_there_is_no_session_should_refuse() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let scroll = || shell.run("diagnostic-tools.scroll-to", &[("start", "3000")]);

    // Act
    let before = scroll();
    shell.run_session(100_000);
    shell.collect(DiagnosticTools::end_session);
    let after_the_end = scroll();
    switch(&shell, false);
    let while_hidden = scroll();

    // Assert
    for refused in [before, while_hidden] {
        assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("scroll")), "{refused:?}");
    }
    assert_eq!(after_the_end, CommandOutcome::Completed);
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

/// Covers DIAGTOOLS-014: Output chooses the source of the tools and shows the Output window, also before there was a session.
#[test]
fn show_output_when_run_should_show_the_source_of_the_tools() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let shown_count: Rc<Cell<usize>> = Rc::default();
    let counted = Rc::clone(&shown_count);
    let show: CommandHandler = Rc::new(move |_, _| {
        counted.set(counted.get().saturating_add(1));
        Ok(())
    });
    shell
        .context
        .update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("view.output"), "Output"), Some(show)))
        .expect("nothing else shows the Output window");
    shell.context.update(|app| OutputService::register(app, "Build").map(drop)).expect("nothing else has the name");
    let is_other_chosen = shell.context.update(|app| OutputService::choose(app, "Build"));

    // Act
    let outcome = shell.run("diagnostic-tools.show-output", &[]);

    // Assert
    let output = shell.context.update(|app| StateRegistry::read(app, "output.text")).unwrap_or_default();
    assert!(is_other_chosen);
    assert_eq!((outcome, shown_count.get()), (CommandOutcome::Completed, 1));
    assert_eq!(output.get("selected"), Some(&json!("Diagnostic Tools")));
}

/// Covers DIAGTOOLS-014: where Rustide runs without the Output window, the command says so and does not answer as if it had worked.
#[test]
fn show_output_when_there_is_no_output_window_should_fail() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");

    // Act
    let outcome = shell.run("diagnostic-tools.show-output", &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Output")), "{outcome:?}");
}

/// Covers DIAGTOOLS-013, DIAGTOOLS-060 (AGENTS.md rule 30): what a later stage brings is there and marked as not implemented.
#[test]
fn later_commands_when_run_should_say_that_they_are_not_implemented() {
    let shell = DiagnosticShell::new().expect("the shell opens");
    for command in [
        "diagnostic-tools.toggle-counters",
        "diagnostic-tools.settings",
        "diagnostic-tools.show-counters",
        "diagnostic-tools.show-memory-usage",
        "diagnostic-tools.show-cpu-usage",
        "diagnostic-tools.record-cpu-profile",
    ] {
        assert!(matches!(shell.run(command, &[]), CommandOutcome::NotImplemented { .. }), "{command}");
    }
}

/// Covers DIAGTOOLS-081 with AGENTS.md rule 60: without the Memory Profiler there is nothing that takes a snapshot, and the command does not look as if it had.
#[test]
fn take_snapshot_when_there_is_no_memory_profiler_should_not_say_that_it_worked() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);

    // Act
    let outcome = shell.run("diagnostic-tools.take-snapshot", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
}

/// Covers DIAGTOOLS-081 with MEMPROF-037: Take Snapshot runs the command of the Memory Profiler once while the program runs, and at a pause or without a
/// session it fails and does not.
#[test]
fn take_snapshot_when_the_program_runs_should_take_the_one_of_the_memory_profiler() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let taken = Rc::new(Cell::new(0));
    let count = Rc::clone(&taken);
    let handler: CommandHandler = Rc::new(move |_, _| {
        count.set(count.get() + 1);
        Ok(())
    });
    let stand_in = Command::new(CommandId::new("memory-profiler.take-snapshot"), "Take Snapshot");
    shell.context.update(|app| CommandDispatcher::register(app, stand_in, Some(handler))).expect("the command is new");
    let take = || (shell.run("diagnostic-tools.take-snapshot", &[]), taken.get());

    // Act
    let without_a_session = take();
    shell.run_session(1_000);
    let while_it_runs = take();
    shell.pause(1_500, PauseKind::Breakpoint, 3);
    let at_a_pause = take();

    // Assert
    assert!(matches!(without_a_session, (CommandOutcome::Failed { .. }, 0)), "{without_a_session:?}");
    assert_eq!(while_it_runs, (CommandOutcome::Completed, 1));
    assert!(matches!(at_a_pause, (CommandOutcome::Failed { .. }, 1)), "{at_a_pause:?}");
}

/// Covers DIAGTOOLS-081: the link Take Snapshot in Summary can be clicked only while the program runs, and is no longer marked as not implemented.
#[test]
fn summary_when_the_program_pauses_should_dim_take_snapshot() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let link = || {
        let parts = shell.window("/summary").as_array().cloned().unwrap_or_default();
        let links = parts.iter().filter_map(|part| part.pointer("/links/0"));
        let taking = links.into_iter().find(|link| link.get("command") == Some(&json!("diagnostic-tools.take-snapshot"))).cloned().unwrap_or_default();
        (taking.get("isImplemented").cloned(), taking.get("isEnabled").cloned())
    };

    // Act
    shell.run_session(1_000);
    let while_it_runs = link();
    shell.pause(1_500, PauseKind::Breakpoint, 3);
    let at_a_pause = link();

    // Assert
    assert_eq!((while_it_runs, at_a_pause), ((Some(json!(true)), Some(json!(true))), (Some(json!(true)), Some(json!(false)))));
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

/// The option that switches the collecting on, as the options window knows it.
const ENABLED: Setting<bool> = Setting { name: "debug.diagnostic-tools", default: true, description: "" };

/// Gives the option the value `is_on`.
fn switch(shell: &DiagnosticShell, is_on: bool) {
    shell.context.update(|app| SettingsRegistry::set(app, &ENABLED, is_on));
    shell.context.run_until_parked();
}

/// Covers DIAGTOOLS-140, DIAGTOOLS-072: a pause whose place is told later is listed at once without it, and gets it then, for the search as well.
#[test]
fn place_pause_when_the_place_is_told_later_should_add_it_to_the_pause() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    shell.run("diagnostic-tools.search-events", &[("text", "orders")]);
    let pause = |thread| Pause { kind: PauseKind::Breakpoint, place: None, thread: Some(thread) };
    shell.collect(|tools, context| tools.pause(Duration::from_secs(2), pause(1), context));
    let before = shell.events();

    // Act
    shell.collect(|tools, context| tools.place_pause(&EventPlace { file: "/shop/Orders.cs".into(), line: 20 }, context));

    // Assert
    assert_eq!(before, Vec::<String>::new());
    assert_eq!(shell.events(), ["Breakpoint: Orders.cs line 20"]);
    assert_eq!(shell.part("debug.diagnostic-events", 0, 1).pointer("/events/0/hasSource"), Some(&json!(true)));

    // Act
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        tools.place_pause(&EventPlace { file: "/shop/Orders.cs".into(), line: 99 }, context);
    });

    // Assert
    assert_eq!(shell.events(), ["Breakpoint: Orders.cs line 20"], "a program that runs stands nowhere");
}

/// Covers DIAGTOOLS-145: what is told late has the time at which it happened, and counts as the event before it where the order asks for that.
#[test]
fn add_exception_when_told_late_should_keep_its_time_and_the_order() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);
    let times = || texts(&shell.part("debug.diagnostic-events", 0, 10), "/events", "time");

    // Act
    shell.collect(|tools, context| tools.add_exception(Duration::from_secs(3), Some(1), "Shop.CartException", context));
    shell.pause(6_000, PauseKind::Breakpoint, 20);
    shell.collect(|tools, context| tools.add_output(Duration::from_secs(4), None, "total 12", context));

    // Assert
    assert_eq!(times(), ["3.00s", "6.00s", "6.00s"]);
    assert_eq!(shell.collected("/sessionMilliseconds"), 6_000);
}

/// Covers DIAGTOOLS-145, DIAGTOOLS-100: an exception and a collection that are told after the end are added with their times, none later than the end, and
/// neither the session time nor the view moves.
#[test]
fn add_exception_when_told_after_the_end_should_add_it_without_moving_the_session() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);
    shell.collect(DiagnosticTools::end_session);
    let session = || ["/collection", "/sessionMilliseconds", "/view", "/memory"].map(|part| shell.collected(part));
    let at_the_end = session();

    // Act
    shell.collect(|tools, context| {
        tools.add_exception(Duration::from_secs(3), Some(1), "Shop.CartException", context);
        tools.add_exception(Duration::from_secs(9), Some(1), "Shop.LateException", context);
        tools.add_collection(Duration::from_secs(9), 1, context);
    });

    // Assert
    assert_eq!(texts(&shell.part("debug.diagnostic-events", 0, 10), "/events", "time"), ["3.00s", "5.00s"]);
    assert_eq!(shell.collected("/collectionCount"), 1);
    assert_eq!(session(), at_the_end);
}

/// Covers DIAGTOOLS-145, DIAGTOOLS-130: values that are taken later than the present was told have the time at which they were measured, and the present stays.
#[test]
fn add_memory_when_told_late_should_keep_its_time() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.collect(DiagnosticTools::begin_session);

    // Act
    shell.collect(|tools, context| {
        tools.advance(Duration::from_secs(5), context);
        for second in 1..=4 {
            tools.add_memory(Duration::from_secs(second), 100 * 1024 * 1024, context);
            tools.add_processor_share(Duration::from_secs(second), 25.0, context);
        }
    });

    // Assert
    for state in ["debug.diagnostic-memory", "debug.diagnostic-processor"] {
        let values = shell.part(state, 0, 10);
        let times: Vec<f64> = values.pointer("/values").and_then(Value::as_array).into_iter().flatten().map(|value| number(&value["milliseconds"])).collect();
        assert_eq!(times, [1_000.0, 2_000.0, 3_000.0, 4_000.0], "{state}");
    }
    assert_eq!(shell.collected("/sessionMilliseconds"), 5_000);
}

/// Covers DIAGTOOLS-048: while the program is paused the time line stands still, so the pause takes no room and leaves no gap.
#[test]
fn go_on_when_the_program_was_paused_should_continue_the_time_line_without_a_gap() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);

    // Act
    shell.pause(5_000, PauseKind::Breakpoint, 20);
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        tools.add_memory(Duration::from_millis(5_250), 100 * 1024 * 1024, context);
    });

    // Assert
    let values = shell.part("debug.diagnostic-memory", 0, 200);
    let times: Vec<f64> = values.pointer("/values").and_then(Value::as_array).into_iter().flatten().map(|value| number(&value["milliseconds"])).collect();
    assert_eq!(times.last(), Some(&5_250.0));
    assert!(times.iter().zip(times.iter().skip(1)).all(|(earlier, later)| later - earlier <= 250.0), "{times:?}");
}

/// Covers DIAGTOOLS-138: Reset View shows the whole session after its end, and drops the selection.
#[test]
fn reset_view_when_the_session_has_ended_should_show_all_of_it() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(100_000);
    shell.collect(DiagnosticTools::end_session);
    let ends = || (shell.collected("/view/startMilliseconds"), shell.collected("/view/endMilliseconds"));
    let whole = ends();
    assert!(!shell.is_enabled("diagnostic-tools.reset-view"));

    // Act
    shell.run("diagnostic-tools.select-time", &[("start", "20000"), ("end", "40000")]);
    shell.run("diagnostic-tools.zoom-to-selection", &[]);
    let zoomed = ends();
    shell.run("diagnostic-tools.reset-view", &[]);

    // Assert
    assert_ne!(zoomed, whole);
    assert_eq!((ends(), shell.collected("/selection")), (whole, Value::Null));
}

/// Covers DIAGTOOLS-136: the chosen tools are kept in their settings, both on at first, and without the memory there are no marks of collections either.
#[test]
fn toggle_tool_when_run_should_keep_the_choice_in_its_setting() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    let setting = |name| Setting { name, default: false, description: "" };
    let chosen = || {
        let names = ["debug.diagnostic-tools-cpu-usage", "debug.diagnostic-tools-memory-usage"];
        shell.context.read(|app| {
            names.map(|name| SettingsRegistry::settings(app).iter().any(|(known, _)| *known == name).then(|| SettingsRegistry::get(app, &setting(name))))
        })
    };
    shell.run("diagnostic-tools.toggle-cpu-usage", &[]);
    shell.run("diagnostic-tools.toggle-cpu-usage", &[]);
    let both_on = chosen();

    // Act
    shell.run("diagnostic-tools.toggle-memory-usage", &[]);
    shell.run_session(1_000);
    shell.collect(|tools, context| tools.add_collection(Duration::from_millis(500), 0, context));

    // Assert
    assert_eq!(both_on[0], Some(true));
    assert_eq!(chosen(), [Some(true), Some(false)]);
    assert_eq!(shell.collected("/collectionCount"), 0);
}

/// Covers DIAGTOOLS-142: what the runtime does not tell is said in a bar that can be closed, comes back when more is missing, and is gone with the next
/// session. The graphs stay as they are.
#[test]
fn add_runtime_problem_when_called_should_say_it_in_the_information() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);

    // Act
    shell.collect(|tools, context| tools.add_runtime_problem("Collections are missing.", context));

    // Assert
    assert_eq!(shell.window("/information"), "Collections are missing.");
    assert_eq!(shell.collected("/runtimeProblem"), "Collections are missing.");
    assert_eq!((shell.collected("/memory/problem"), shell.collected("/processor/problem")), (Value::Null, Value::Null));

    // Act
    shell.run("diagnostic-tools.close-information", &[]);
    let closed = shell.window("/information");
    shell.collect(|tools, context| tools.add_runtime_problem("Exceptions are missing.", context));

    // Assert
    assert_eq!(closed, Value::Null);
    assert_eq!(shell.window("/information"), "Collections are missing. Exceptions are missing.");

    // Act
    shell.run_session(1_000);

    // Assert
    assert_eq!((shell.window("/information"), shell.collected("/runtimeProblem")), (Value::Null, Value::Null));
}

/// Covers DIAGTOOLS-006, DIAGTOOLS-146: while the option is off the window says so and has only the menu Select Tools, and what an earlier session collected
/// comes back with the option.
#[test]
fn window_when_switched_off_should_say_so_and_hide_the_last_session() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);
    shell.collect(DiagnosticTools::end_session);
    let commands = || texts(&shell.window("/toolbar"), "", "command");
    let all_commands = commands();

    // Act
    switch(&shell, false);

    // Assert
    assert!(shell.window("/message").as_str().is_some_and(|text| text.contains("switched off")), "{}", shell.window("/message"));
    assert_eq!(shell.collected("/message"), shell.window("/message"));
    assert_eq!((shell.window("/graphs"), shell.window("/sessionText")), (json!([]), Value::Null));
    assert_eq!(commands(), ["diagnostic-tools.open-tools-menu"]);
    assert!(all_commands.len() > 1, "{all_commands:?}");
    assert!(!shell.is_enabled("diagnostic-tools.zoom-in"));
    assert!(matches!(shell.run("diagnostic-tools.select-time", &[("start", "0"), ("end", "900")]), CommandOutcome::Failed { .. }));

    // Act
    switch(&shell, true);

    // Assert
    assert_eq!(shell.window("/message"), Value::Null);
    assert_eq!(shell.window("/graphs").as_array().map(Vec::len), Some(3));
}

/// Covers DIAGTOOLS-006: showing the window while the option is off asks whether to switch it on, and only Yes does.
#[test]
fn show_diagnostic_tools_when_switched_off_should_ask_whether_to_switch_it_on() {
    for (answer, is_on) in [("no", false), ("yes", true)] {
        // Arrange
        let shell = DiagnosticShell::new().expect("the shell opens");
        switch(&shell, false);

        // Act
        shell.run("view.diagnostic-tools", &[]);
        let question = shell.state("shell.question", "/id");
        let while_asking = shell.context.read(|app| SettingsRegistry::get(app, &ENABLED));
        let answered = shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]);

        // Assert
        assert_eq!((while_asking, answered), (false, CommandOutcome::Completed), "{answer}: {question}");
        assert_eq!(shell.context.read(|app| SettingsRegistry::get(app, &ENABLED)), is_on, "{answer}");
    }

    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");

    // Act
    shell.run("view.diagnostic-tools", &[]);

    // Assert
    assert_eq!(shell.state("shell.question", "/id"), Value::Null, "nothing is asked while it is on");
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
