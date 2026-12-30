//! Integration tests for the page of a session with its graph (MEMPROF-017 to MEMPROF-029, MEMPROF-046).

use std::time::Duration;

use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::CommandOutcome;
use rustide_platform::ProcessUsage;
use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep, FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent};
use rustide_user_interface::{DebuggedProgramEvent, StatePart, StateRegistry};
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    profiler_shell::{ProfilerShell, profiling},
    profiler_window::{click, draw, middle_of, open_window, resize, turn_wheel},
};

/// The private bytes of the measured program.
const PRIVATE_BYTES: u64 = 100_000_000;

/// The sizes that its runtime tells: the generations 0, 1 and 2, the large and the pinned objects.
const SIZES: [u64; 5] = [1_000_000, 2_000_000, 30_000_000, 4_000_000, 500_000];

/// Returns a shell with a session of the program 30, whose memory is measured, once its first sizes have come.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
pub(crate) fn measured() -> ProfilerShell {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let events = [FakeTraceEvent::collection(10, 1, 2), FakeTraceEvent::collection_end(15, 1), FakeTraceEvent::heap_sizes(16, SIZES)];
    let trace = FakeTrace::new(0, 1_000).with_heap_kinds().with_events(&events);
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
    process.set_usage(ProcessUsage { private_bytes: PRIVATE_BYTES, processor_time: Duration::ZERO });
    computer.set_measured(30, process);
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell.wait_until(|waiting| graph(waiting, "/hasHeap") == true && graph(waiting, "/sizes/total").as_u64() >= Some(PRIVATE_BYTES));
    shell
}

/// Returns what stands at `pointer` in the state of the graph.
fn graph(shell: &ProfilerShell, pointer: &str) -> Value {
    let part = StatePart::new(Some(0), Some(10));
    let state = shell.context.read(|app| StateRegistry::read_part(app, "memory-profiler.graph", part)).unwrap_or_default();
    state.pointer(pointer).cloned().unwrap_or_default()
}

/// Returns the start and the end of the stretch in view.
pub(crate) fn stretch(shell: &ProfilerShell) -> (u64, u64) {
    let end = |name: &str| graph(shell, &format!("/stretch/{name}")).as_u64().unwrap_or_default();
    (end("start"), end("end"))
}

/// Takes `count` snapshots.
fn take_snapshots(shell: &ProfilerShell, count: usize) {
    for _ in 0..count {
        shell.run("memory-profiler.take-snapshot", &[]);
        shell.settle();
    }
}

/// Covers MEMPROF-017, MEMPROF-021, MEMPROF-023 and MEMPROF-141.
#[test]
fn run_when_a_program_is_attached_should_show_its_memory_by_kinds() {
    // Act
    let shell = measured();

    // Assert
    let sizes = ["generation0", "generation1", "generation2", "largeAndPinned", "unmanaged"].map(|area| graph(&shell, &format!("/sizes/{area}")));
    assert_eq!(sizes, [1_000_000, 2_000_000, 30_000_000, 4_500_000, 62_500_000].map(|bytes: u64| json!(bytes)));
    assert_eq!((graph(&shell, "/collectionCount"), graph(&shell, "/collections/0/generation")), (json!(1), json!(2)));
    assert_eq!((shell.state("/isPageShown"), shell.state("/view")), (json!(true), Value::Null));
    assert!(graph(&shell, "/rowCount").as_u64() > Some(0) && graph(&shell, "/rows/0/total").is_u64());
}

/// Covers MEMPROF-018 and MEMPROF-140: the commands change which part of the time is in view.
#[test]
fn run_when_another_part_of_the_time_is_asked_for_should_show_it() {
    // Arrange
    let shell = measured();
    let before = stretch(&shell);

    // Act
    let shown = shell.run("memory-profiler.show-stretch", &[("start", "1000000"), ("end", "1020000")]);
    let asked = (stretch(&shell), graph(&shell, "/isFollowing"));
    shell.run("memory-profiler.zoom-in-graph", &[("time", "1000000")]);
    let zoomed_in = stretch(&shell);
    shell.run("memory-profiler.zoom-out-graph", &[]);
    let zoomed_out = stretch(&shell);
    shell.run("memory-profiler.show-whole-time", &[]);
    let whole = (graph(&shell, "/isWhole"), stretch(&shell).0);
    shell.run("memory-profiler.follow-graph", &[]);

    // Assert
    assert_eq!((shown, asked), (CommandOutcome::Completed, ((1_000_000, 1_020_000), json!(false))));
    assert!(zoomed_in.0 == 1_000_000 && zoomed_in.1 < 1_020_000 && zoomed_out.0 < zoomed_in.0 && zoomed_out.1 > zoomed_in.1, "{zoomed_in:?} {zoomed_out:?}");
    assert_eq!((whole, graph(&shell, "/isFollowing"), before.0), ((json!(true), 0), json!(true), 0));
}

/// Covers MEMPROF-140 and MEMPROF-124: what is no time is refused, and nothing changes.
#[test]
fn run_when_the_time_makes_no_sense_should_be_refused() {
    // Arrange
    let shell = measured();
    let before = stretch(&shell).0;

    // Act
    let outcomes = [
        shell.run("memory-profiler.show-stretch", &[]),
        shell.run("memory-profiler.show-stretch", &[("start", "10")]),
        shell.run("memory-profiler.show-stretch", &[("start", "10"), ("end", "10")]),
        shell.run("memory-profiler.show-stretch", &[("start", "-1"), ("end", "10")]),
        shell.run("memory-profiler.show-stretch", &[("start", "0"), ("end", "inf")]),
        shell.run("memory-profiler.zoom-in-graph", &[("time", "NaN")]),
        shell.run("memory-profiler.point-in-graph", &[("time", "noon")]),
    ];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!((stretch(&shell).0, graph(&shell, "/pointer")), (before, Value::Null));
}

/// Covers MEMPROF-022: the sizes at a time, and the box for unmanaged memory.
#[test]
fn run_when_a_time_is_pointed_at_should_tell_the_sizes_then() {
    // Arrange
    let shell = measured();
    let last = graph(&shell, "/rows/0/time").to_string();
    assert_ne!(last, "null", "the points have times");

    // Act
    shell.run("memory-profiler.point-in-graph", &[("time", &last)]);
    let pointed = (graph(&shell, "/pointer/time").to_string(), graph(&shell, "/pointer/sizes/total").is_u64());
    shell.run("memory-profiler.point-in-graph", &[]);
    let left = graph(&shell, "/pointer");
    shell.run("memory-profiler.toggle-unmanaged-memory", &[]);

    // Assert
    assert_eq!((pointed, left), ((last, true), Value::Null));
    assert_eq!(graph(&shell, "/showsUnmanaged"), false);
}

/// Covers MEMPROF-024: the program is asked, and why that has failed is said.
#[test]
fn run_when_garbage_is_to_be_collected_should_ask_the_program() {
    // Arrange
    let shell = measured();

    // Act
    let outcome = shell.run("memory-profiler.collect-garbage", &[]);
    shell.wait_until(|waiting| !waiting.computer.collected().is_empty() && graph(waiting, "/collectGarbage/isEnabled") == true);
    let after_the_first = graph(&shell, "/problem");
    shell.computer.refuse_requests();
    shell.run("memory-profiler.collect-garbage", &[]);
    shell.wait_until(|waiting| graph(waiting, "/problem").is_string());

    // Assert
    assert_eq!((outcome, after_the_first), (CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.computer.collected().first(), Some(&30));
}

/// Covers MEMPROF-020: a program is ended only after its question.
#[test]
fn run_when_the_program_is_to_be_ended_should_ask_first() {
    // Arrange
    let shell = measured();

    // Act
    let first = shell.run("memory-profiler.end-program", &[]);
    shell.answer(&first, "cancel");
    let after_cancel = shell.computer.stopped();
    let second = shell.run("memory-profiler.end-program", &[]);
    shell.answer(&second, "end");
    shell.wait_until(|waiting| !waiting.computer.stopped().is_empty());

    // Assert
    assert_eq!((after_cancel, shell.computer.stopped()), (Vec::new(), vec![30]));
}

/// Covers MEMPROF-020: a program that is debugged belongs to the debugger, so the profiler does not end it itself.
#[test]
fn run_when_a_debugged_program_is_to_be_ended_should_leave_it_to_the_debugger() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);
    shell.run("debug.memory-profiler", &[]);

    // Act
    let asked = shell.run("memory-profiler.end-program", &[]);
    shell.answer(&asked, "end");

    // Assert
    assert_eq!((shell.state("/session/origin"), shell.computer.stopped()), (json!("debugged"), Vec::new()));
}

/// Covers MEMPROF-018 and MEMPROF-028: the graph stays when the program has ended, and nothing can be asked of it any more.
#[test]
fn run_when_the_program_has_ended_should_keep_the_graph() {
    // Arrange
    let shell = measured();

    // Act
    shell.computer.end_program(30);
    shell.wait_until(|waiting| waiting.state("/session/connection") == "ended");
    let zoomed = shell.run("memory-profiler.zoom-in-graph", &[("time", "0")]);
    let refused = [shell.run("memory-profiler.collect-garbage", &[]), shell.run("memory-profiler.end-program", &[])];

    // Assert
    assert_eq!((zoomed, graph(&shell, "/isRunning")), (CommandOutcome::Completed, json!(false)));
    assert_eq!(graph(&shell, "/sizes/generation2"), 30_000_000);
    assert!(refused.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed | CommandOutcome::Asked { .. })), "{refused:?}");
}

/// Covers MEMPROF-017: a snapshot from a file has a page without a graph, which says why.
#[test]
fn run_when_the_snapshot_is_from_a_file_should_say_that_there_is_no_graph() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("orders.rtsnapshot");
    let shell = profiling(&FakeHeapStep::small_heap());
    take_snapshots(&shell, 1);
    shell.run("memory-profiler.save-snapshot", &[("snapshot", &shell.snapshot_id(0)), ("path", &path.to_string_lossy())]);
    shell.wait_until(|_| path.exists());
    shell.run("memory-profiler.open-file", &[("path", &path.to_string_lossy())]);
    shell.wait_until(|waiting| waiting.state("/session/origin") == "file");

    // Act
    shell.run("memory-profiler.show-session", &[]);
    let mut window = open_window(&shell);

    // Assert
    assert!(graph(&shell, "/message").is_string() && graph(&shell, "/rows").is_null());
    let drawn = ["memory-profiler-page", "memory-profiler-message", "memory-profiler-graph"].map(|name| window.debug_bounds(name).is_some());
    assert_eq!(drawn, [true, true, false]);
}

/// Covers MEMPROF-017, MEMPROF-019, MEMPROF-022 and MEMPROF-025: the parts of the page, and the tiles side by side, going on in a new line.
#[test]
fn render_when_a_session_has_snapshots_should_draw_the_page() {
    // Arrange
    let shell = measured();
    take_snapshots(&shell, 5);

    // Act
    let mut window = open_window(&shell);

    // Assert
    let bounds = ["graph", "legend", "strip", "strip-frame", "unmanaged", "comparison", "graph-snapshot-1"];
    let missing: Vec<&str> = bounds.into_iter().filter(|name| window.debug_bounds(format!("memory-profiler-{name}").leak()).is_none()).collect();
    assert_eq!(missing, Vec::<&str>::new());
    let mut place = |name| window.debug_bounds(name).unwrap_or_default();
    let (first, second, last) = (place("memory-snapshot-1"), place("memory-snapshot-2"), place("memory-snapshot-5"));
    assert!(second.left() >= first.right() && second.top() == first.top(), "{first:?} {second:?}");
    assert!(last.top() >= first.bottom(), "{first:?} {last:?}");
    let (graph_place, legend) = (place("memory-profiler-graph"), place("memory-profiler-legend"));
    assert!(legend.left() >= graph_place.right() && graph_place.bottom() <= first.top(), "{graph_place:?} {legend:?}");
}

/// Covers MEMPROF-018: the wheel makes the part in view shorter around the time below the pointer, the graph can be dragged, and the frame in the strip too.
#[test]
fn simulate_event_when_the_mouse_is_used_in_the_graph_should_change_the_part_in_view() {
    // Arrange
    let shell = measured();
    let mut window = open_window(&shell);
    shell.run("memory-profiler.show-stretch", &[("start", "0"), ("end", "100")]);
    draw(&mut window);
    let position = middle_of(&mut window, "memory-profiler-graph");
    let length = |shown: (u64, u64)| shown.1.saturating_sub(shown.0);
    let before = stretch(&shell);

    // Act
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(50.0))), ..ScrollEvent::default() });
    draw(&mut window);
    let zoomed = stretch(&shell);
    window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
    draw(&mut window);
    window.simulate_mouse_move(point(position.x + px(5_000.0), position.y), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    draw(&mut window);

    // Assert
    assert!(length(zoomed) < length(before) && zoomed.0 > before.0, "{before:?} {zoomed:?}");
    assert_eq!(stretch(&shell).0, 0, "it was dragged to the beginning");
}

/// Covers MEMPROF-017 and MEMPROF-060: the first block leads to the page from every view, and Back to the view.
#[test]
fn simulate_click_when_the_block_of_the_session_is_clicked_should_show_the_page() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    take_snapshots(&shell, 1);
    shell.open_snapshot(0);
    let mut window = open_window(&shell);
    let before = window.debug_bounds("memory-profiler-page").is_some();

    // Act
    click(&mut window, "memory-profiler-block-session", MouseButton::Left, 1);
    let page = (shell.state("/isPageShown"), shell.state("/trail/0/isBelowPresent"), window.debug_bounds("memory-profiler-page").is_some());
    shell.run("memory-profiler.back", &[]);

    // Assert
    assert_eq!((before, page), (false, (json!(true), json!(true), true)));
    assert_eq!((shell.state("/isPageShown"), shell.state("/view")), (json!(false), json!("types")));
}

/// Covers MEMPROF-026 and MEMPROF-140: a condition takes a snapshot by itself, at most as many as it may, and ends then.
#[test]
fn run_when_a_condition_is_met_should_take_a_snapshot() {
    // Arrange
    let process = FakeMeasuredProcess::default();
    process.set_usage(ProcessUsage { private_bytes: PRIVATE_BYTES, processor_time: Duration::ZERO });
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    computer.set_measured(30, process.clone());
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell.wait_until(|waiting| graph(waiting, "/sizes/total") == PRIVATE_BYTES);

    // Act
    let started = shell.run("memory-profiler.start-condition", &[("grown-megabytes", "50"), ("most", "1")]);
    let active = (graph(&shell, "/condition/grown-megabytes"), shell.state("/snapshots"));
    process.set_usage(ProcessUsage { private_bytes: PRIVATE_BYTES * 2, processor_time: Duration::ZERO });
    shell.wait_until(|waiting| waiting.state("/snapshots/0/state") == "complete");

    // Assert
    assert_eq!((started, active), (CommandOutcome::Completed, (json!(50), json!([]))));
    assert_eq!((graph(&shell, "/condition"), shell.state("/snapshots").as_array().map(Vec::len)), (Value::Null, Some(1)));
}

/// Covers MEMPROF-026 and MEMPROF-140: the dialog is filled, started, stopped and canceled by commands, and what makes no sense starts nothing.
#[test]
fn run_when_the_dialog_for_a_condition_is_used_should_start_what_it_says() {
    // Arrange
    let shell = measured();
    let set = |name: &str, text: &str| shell.run("memory-profiler.set-condition", &[("condition", name), ("text", text), ("wanted", "true")]);

    // Act
    let early = [set("minutes", "5"), shell.run("memory-profiler.start-condition", &[]), shell.run("memory-profiler.stop-condition", &[])];
    let opened = shell.run("memory-profiler.snapshot-on-condition", &[]);
    set("minutes", "often");
    let wrong = (graph(&shell, "/conditionDialog/problem").is_string(), shell.run("memory-profiler.start-condition", &[]));
    set("minutes", "7");
    let started = shell.run("memory-profiler.start-condition", &[]);
    let active = (graph(&shell, "/condition/minutes"), graph(&shell, "/conditionDialog"));
    shell.run("memory-profiler.stop-condition", &[]);
    shell.run("memory-profiler.snapshot-on-condition", &[]);
    shell.run("memory-profiler.cancel-condition", &[]);

    // Assert
    assert!(early.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed)), "{early:?}");
    assert!(wrong.0 && matches!(wrong.1, CommandOutcome::Failed { .. }), "{wrong:?}");
    assert_eq!((opened, started, active), (CommandOutcome::Completed, CommandOutcome::Completed, (json!(7), Value::Null)));
    assert_eq!((graph(&shell, "/condition"), graph(&shell, "/conditionDialog")), (Value::Null, Value::Null));
}

/// Covers MEMPROF-009: on a low page every part keeps its height and covers no other. The page scrolls up to its end, and the bar with the buttons stays.
#[test]
fn simulate_event_when_the_page_is_too_low_should_scroll_it_as_a_whole() {
    // Arrange
    let shell = measured();
    take_snapshots(&shell, 2);
    let mut window = open_window(&shell);
    let names = ["memory-profiler-graph", "memory-snapshot-1", "memory-profiler-comparison"];
    let tall = names.map(|name| window.debug_bounds(name).unwrap_or_default());
    let bar_with_room = window.debug_bounds("memory-profiler-page-scroll-bar");

    // Act
    resize(&mut window, 1_400.0, 400.0);
    let (low, bar) = (names.map(|name| window.debug_bounds(name).unwrap_or_default()), window.debug_bounds("memory-profiler-page-scroll-bar"));
    let buttons = window.debug_bounds("memory-profiler-program");
    turn_wheel(&mut window, "memory-profiler-legend", -10_000.0);
    let scrolled = names.map(|name| window.debug_bounds(name).unwrap_or_default());

    // Assert
    let page = window.debug_bounds("memory-profiler-page").unwrap_or_default();
    assert!(bar_with_room.is_none() && bar.is_some(), "{bar_with_room:?} {bar:?}");
    for (case, places) in [("low", low), ("scrolled", scrolled)] {
        assert_eq!(places.map(|place| place.size.height), tall.map(|place| place.size.height), "case: {case}");
        assert!(places.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "case: {case}: {places:?}");
    }
    assert!(low[2].bottom() > page.bottom() && scrolled[2].bottom() <= page.bottom() + px(0.5), "{low:?} {scrolled:?} in {page:?}");
    assert!(buttons.is_some() && window.debug_bounds("memory-profiler-program") == buttons, "the bar with the buttons stays: {buttons:?}");
}

/// Covers MEMPROF-009 and MEMPROF-018: over the graph the wheel changes the part in view and does not scroll the page.
#[test]
fn simulate_event_when_the_wheel_turns_over_the_graph_should_not_scroll_the_page() {
    // Arrange
    let shell = measured();
    take_snapshots(&shell, 1);
    let mut window = open_window(&shell);
    resize(&mut window, 1_400.0, 400.0);
    shell.run("memory-profiler.show-stretch", &[("start", "0"), ("end", "100")]);
    draw(&mut window);
    // Scrolled down a little, the page could go up again.
    turn_wheel(&mut window, "memory-profiler-legend", -30.0);
    let (before, place) = (stretch(&shell), window.debug_bounds("memory-profiler-graph"));

    // Act
    turn_wheel(&mut window, "memory-profiler-graph", 20.0);

    // Assert
    assert_ne!(stretch(&shell), before);
    assert!(place.is_some() && window.debug_bounds("memory-profiler-graph") == place, "{place:?}");
}

/// Covers MEMPROF-009 and MEMPROF-049: the tile of a snapshot that is selected comes into view on a low page.
#[test]
fn render_when_another_snapshot_is_selected_should_bring_its_tile_into_view() {
    // Arrange
    let shell = measured();
    take_snapshots(&shell, 5);
    let mut window = open_window(&shell);
    resize(&mut window, 1_400.0, 300.0);
    let page = window.debug_bounds("memory-profiler-page").unwrap_or_default();
    let before = window.debug_bounds("memory-snapshot-5").unwrap_or_default();

    for (place, name) in [(4, "memory-snapshot-5"), (0, "memory-snapshot-1")] {
        // Act
        shell.run("memory-profiler.select-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
        draw(&mut window);
        draw(&mut window);

        // Assert
        let tile = window.debug_bounds(name).unwrap_or_default();
        assert!(tile.top() >= page.top() && tile.bottom() <= page.bottom(), "{name}: {tile:?} in {page:?}");
    }
    assert!(before.bottom() > page.bottom(), "the last tile was out of view: {before:?} in {page:?}");
}
