//! Integration tests for choosing a program: the list of the running ones, attaching to one, detaching, and the program of a debugging session.

use std::{io::ErrorKind, thread, time::Duration};

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::PauseReason;
use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep};
use rustide_user_interface::DebuggedProgramEvent;
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};

use crate::profiler_shell::{ProfilerShell, two_programs};

/// Returns the shell on a computer with three programs, one of which was started with `dotnet`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn shell_with_programs() -> ProfilerShell {
    let computer = FakeMemoryProfiler::new();
    let runtime = || FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    computer.add_program(30, "Shop", runtime());
    computer.add_program(20, "dotnet", runtime());
    computer.add_program(100, "Bank", runtime());
    computer.set_entry_assembly(20, "/srv/apps/Mail.dll");
    ProfilerShell::new(computer).expect("the shell starts")
}

/// Returns the shell with the programs 30 and 31, on a computer that keeps the three objects of one snapshot, but not those of two.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn shell_with_room_for_one_snapshot() -> ProfilerShell {
    let computer = two_programs();
    computer.set_maximum(5, 100);
    ProfilerShell::new(computer).expect("the shell starts")
}

/// Takes a snapshot with the arguments `pairs`, and returns the state in which that has ended.
fn end_of_snapshot(shell: &ProfilerShell, pairs: &[(&str, &str)]) -> Value {
    shell.run("memory-profiler.take-snapshot", pairs);
    shell.settle();
    let snapshots = shell.state("/snapshots");
    snapshots.as_array().and_then(|listed| listed.last()).and_then(|last| last.get("state")).cloned().unwrap_or_default()
}

/// Takes snapshots with the arguments `pairs` until one is complete, and returns whether one was. What a closed document has shown is freed on another thread,
/// so that the first ones can come too early.
fn is_there_room_again(shell: &ProfilerShell, pairs: &[(&str, &str)]) -> bool {
    (0..60).any(|_| {
        thread::park_timeout(Duration::from_millis(20));
        end_of_snapshot(shell, pairs) == "complete"
    })
}

/// Covers MEMPROF-004, MEMPROF-010 to MEMPROF-012 and MEMPROF-145.
#[test]
fn run_when_programs_are_running_should_list_them_with_the_names_that_arrive_later() {
    // Arrange
    let shell = shell_with_programs();

    // Act
    shell.open_with_programs(3);
    shell.wait_until(|waiting| waiting.column("name").contains(&json!("Mail.dll")));

    // Assert
    assert_eq!(shell.column("name"), ["Bank", "Mail.dll", "Shop"]);
    assert_eq!(shell.column("process"), [100, 20, 30]);
    assert_eq!(shell.column("row"), ["program-100", "program-20", "program-30"]);
    assert!(shell.column("start").iter().all(|start| start.as_str().is_some_and(|text| !text.is_empty())), "{}", shell.rows(0, 3));
    assert!(shell.state("/programs/note").as_str().is_some_and(|note| !note.is_empty()));
    assert_eq!((shell.state("/programs/isListing"), shell.state("/view")), (json!(false), json!("programs")));
}

/// Covers MEMPROF-011: the programs of Rustide itself have no place in the list, and reading it again finds new ones.
#[test]
fn run_when_programs_are_listed_again_should_show_those_that_run_now() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    shell.computer.end_program(100);
    shell.computer.add_program(5, "Clock", FakeHeapRuntime::silent());

    // Act
    let outcome = shell.run("memory-profiler.refresh-programs", &[]);
    shell.wait_until(|waiting| waiting.column("process").contains(&json!(5)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(!shell.column("process").contains(&json!(100)));
}

/// A list that cannot be made says why.
#[test]
fn run_when_the_programs_cannot_be_listed_should_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.fail_listing(ErrorKind::PermissionDenied);
    let shell = ProfilerShell::new(computer).expect("the shell starts");

    // Act
    shell.run("debug.memory-profiler", &[]);
    shell.wait_until(|waiting| waiting.state("/programs/problem").is_string());

    // Assert
    assert_eq!((shell.state("/programs/isListing"), shell.rows(0, 5).get("rowCount")), (json!(false), Some(&json!(0))));
}

/// Covers MEMPROF-011, MEMPROF-062 and MEMPROF-130.
#[test]
fn run_when_the_list_is_filtered_and_sorted_should_show_only_what_matches_in_that_order() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    shell.wait_until(|waiting| waiting.column("name").contains(&json!("Mail.dll")));

    // Act
    shell.run("memory-profiler.sort", &[("column", "process"), ("direction", "down")]);
    let sorted = shell.column("process");
    shell.run("memory-profiler.filter", &[("text", "0")]);
    let by_number = shell.column("process");
    shell.run("memory-profiler.filter", &[("text", "*sh*p")]);
    let by_name = shell.column("name");
    shell.run("memory-profiler.filter", &[("text", "nothing")]);
    let none = (shell.column("name"), shell.state("/table/message"), shell.state("/table/filter"));
    shell.run("memory-profiler.filter", &[("text", "")]);

    // Assert
    assert_eq!((sorted, by_number, by_name), (vec![json!(100), json!(30), json!(20)], vec![json!(100), json!(30), json!(20)], vec![json!("Shop")]));
    assert!(none.0.is_empty() && none.1.is_string() && none.2 == "nothing", "{none:?}");
    assert_eq!(shell.column("process"), [100, 30, 20]);
    assert_eq!(shell.state("/table/sorting"), json!({ "column": "process", "direction": "down" }));
}

/// Wrong arguments are refused with what is wrong, and change nothing.
#[test]
fn run_when_an_argument_is_wrong_should_refuse() {
    // Arrange
    let shell = shell_with_programs();
    let early = shell.run("memory-profiler.filter", &[("text", "a")]);
    shell.open_with_programs(3);
    let before = shell.rows(0, 3);
    let cases: [(&'static str, &[(&str, &str)]); 11] = [
        ("memory-profiler.filter", &[]),
        ("memory-profiler.sort", &[]),
        ("memory-profiler.sort", &[("column", "bytes"), ("direction", "up")]),
        ("memory-profiler.sort", &[("column", "name"), ("direction", "sideways")]),
        ("memory-profiler.select-row", &[]),
        ("memory-profiler.select-row", &[("row", "program-1")]),
        ("memory-profiler.select-row", &[("row", "nothing")]),
        ("memory-profiler.attach", &[("process", "1")]),
        ("memory-profiler.attach", &[("process", "Shop")]),
        ("memory-profiler.move-splitter", &[]),
        ("memory-profiler.move-splitter", &[("share", "wide")]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {arguments:?}: {outcome:?}");
    }
    assert!(matches!(early, CommandOutcome::Failed { .. }), "{early:?}");
    assert_eq!(shell.rows(0, 3), before);
}

/// Covers MEMPROF-002, MEMPROF-011, MEMPROF-020 and MEMPROF-140.
#[test]
fn run_when_attaching_to_the_selected_program_should_begin_a_session_in_the_document() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    let without_a_row = shell.run("memory-profiler.attach", &[]);

    // Act
    shell.run("memory-profiler.select-row", &[("row", "program-30")]);
    let selected = shell.rows(0, 3).get("selectedRow").cloned();
    let outcome = shell.run("memory-profiler.attach", &[]);

    // Assert
    assert!(matches!(without_a_row, CommandOutcome::Failed { .. }), "{without_a_row:?}");
    assert_eq!(selected, Some(json!("program-30")));
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(shell.titles(), ["Memory Profiler: Shop"]);
    let session = shell.state("/session");
    assert_eq!(
        (session.pointer("/name"), session.pointer("/process"), session.pointer("/origin"), session.pointer("/connection")),
        (Some(&json!("Shop")), Some(&json!(30)), Some(&json!("attached")), Some(&json!("attached")))
    );
    assert_eq!((shell.state("/programs"), shell.state("/takeSnapshot/isEnabled")), (Value::Null, json!(true)));
}

/// Covers MEMPROF-002: each session has a document of its own.
#[test]
fn run_when_a_session_is_in_front_should_open_another_document_for_another_program() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    shell.run("memory-profiler.attach", &[("process", "30")]);

    // Act
    shell.open_with_programs(3);
    let between = shell.titles();
    shell.run("memory-profiler.attach", &[("process", "100")]);

    // Assert
    // A new tab opens before the others.
    assert_eq!(between, ["Memory Profiler", "Memory Profiler: Shop"]);
    assert_eq!(shell.titles(), ["Memory Profiler: Bank", "Memory Profiler: Shop"]);
}

/// Covers MEMPROF-020 and MEMPROF-028.
#[test]
fn run_when_detached_should_keep_the_session_without_snapshots_to_take() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    let early = shell.run("memory-profiler.detach", &[]);
    shell.run("memory-profiler.attach", &[("process", "30")]);

    // Act
    let outcome = shell.run("memory-profiler.detach", &[]);
    let again = shell.run("memory-profiler.detach", &[]);

    // Assert
    assert!(matches!((&early, &outcome, &again), (CommandOutcome::Failed { .. }, CommandOutcome::Completed, CommandOutcome::Failed { .. })));
    assert_eq!((shell.state("/session/connection"), shell.state("/takeSnapshot/isEnabled")), (json!("detached"), json!(false)));
    assert!(shell.state("/takeSnapshot/reason").is_string());
}

/// Covers MEMPROF-028: a program that Rustide only attached to is watched, and its end is told.
#[test]
fn run_when_an_attached_program_ends_should_say_so() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    shell.run("memory-profiler.attach", &[("process", "30")]);

    // Act
    shell.computer.end_program(30);
    shell.wait_until(|waiting| waiting.state("/session/connection") == "ended");

    // Assert
    assert_eq!((shell.state("/session/name"), shell.state("/takeSnapshot/isEnabled")), (json!("Shop"), json!(false)));
}

/// Covers MEMPROF-004, MEMPROF-140 and DIAGTOOLS-081: a snapshot of the program that is debugged opens the document of that program, whichever is in front, and
/// takes the one that is open the next time.
#[test]
fn take_snapshot_when_the_debugged_program_is_meant_should_open_its_document() {
    // Arrange
    let shell = shell_with_programs();
    shell.open_with_programs(3);
    shell.run("memory-profiler.attach", &[("process", "20")]);
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);
    let take = || shell.run("memory-profiler.take-snapshot", &[("program", "debugged")]);

    // Act
    let at_first = take();
    let shown = (shell.state("/session/process"), shell.titles().len());
    let busy = take();
    shell.settle();
    let again = take();
    shell.settle();

    // Assert
    assert_eq!((at_first, again), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(matches!(busy, CommandOutcome::Failed { .. }), "{busy:?}");
    assert_eq!((shown, shell.titles().len()), ((json!(30), 2), 2));
    assert_eq!(shell.state("/snapshots").as_array().map(Vec::len), Some(2));
}

/// Covers DIAGTOOLS-081, MEMPROF-037 and MEMPROF-140: when there can be no snapshot of the program that is debugged, no document opens for it.
#[test]
fn take_snapshot_when_no_debugged_program_runs_should_open_nothing_and_say_why() {
    // Arrange
    let shell = shell_with_programs();
    let take = |program: &str| shell.run("memory-profiler.take-snapshot", &[("program", program)]);

    // Act
    let without_session = take("debugged");
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan]);
    let without_process = take("debugged");
    shell.debugger_tells([
        DebuggedProgramEvent::ProcessKnown { process_id: 30 },
        DebuggedProgramEvent::Ran { step: None },
        DebuggedProgramEvent::Paused { reason: PauseReason::Breakpoint, thread_id: None },
    ]);
    let paused = take("debugged");
    shell.debugger_tells([DebuggedProgramEvent::Ran { step: None }]);
    let unknown = take("another");

    // Assert
    for outcome in [&without_session, &without_process, &paused, &unknown] {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    }
    assert_eq!(shell.titles(), Vec::<String>::new());
}

/// Covers MEMPROF-100 and MEMPROF-124: closing the document of an attached program drops its snapshots, which count no more against the limits.
#[test]
fn close_document_when_it_has_a_snapshot_of_an_attached_program_should_free_it() {
    // Arrange
    let shell = shell_with_room_for_one_snapshot();
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    let ends = [end_of_snapshot(&shell, &[]), end_of_snapshot(&shell, &[])];

    // Act
    shell.answer(&shell.run("window.close-document", &[]), "close");

    // Assert
    assert_eq!((ends, shell.titles().len()), ([json!("complete"), json!("failed")], 0));
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    assert!(is_there_room_again(&shell, &[]), "{}", shell.state("/snapshots/0/problem"));
}

/// Covers MEMPROF-100 and MEMPROF-124: closing the document of the program that is debugged drops its snapshots too, while the debugging goes on (finding 1 of
/// the sweep of the Memory Profiler).
#[test]
fn close_document_when_it_has_a_snapshot_of_the_debugged_program_should_free_it() {
    // Arrange
    let shell = shell_with_room_for_one_snapshot();
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);
    let debugged = [("program", "debugged")];
    let first = end_of_snapshot(&shell, &debugged);
    // The document with the list of the programs stays open, because another one for the debugged program would take the place of the closed one.
    shell.open_with_programs(2);
    let second = end_of_snapshot(&shell, &debugged);

    // Act
    shell.answer(&shell.run("window.close-document", &[]), "close");

    // Assert
    assert_eq!(([first, second], shell.titles()), ([json!("complete"), json!("failed")], vec!["Memory Profiler".to_owned()]));
    shell.run("memory-profiler.attach", &[("process", "31")]);
    assert!(is_there_room_again(&shell, &[]), "{}", shell.state("/snapshots/0/problem"));
}

/// Covers MEMPROF-035 and MEMPROF-100: closing the document of the program that is debugged cancels the snapshot that is being taken, so that there can be one
/// of another program, although the runtime of the first never ends it.
#[test]
fn close_document_when_a_snapshot_of_the_debugged_program_is_being_taken_should_cancel_it() {
    // Arrange
    let computer = two_programs();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::unfinished_small_heap()));
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);
    shell.run("memory-profiler.take-snapshot", &[("program", "debugged")]);
    shell.open_with_programs(2);
    shell.run("debug.memory-profiler", &[]);
    let front = shell.state("/snapshots/0/state");

    // Act
    let closed = shell.run("window.close-document", &[]);

    // Assert
    assert_eq!((front, closed, shell.titles()), (json!("working"), CommandOutcome::Completed, vec!["Memory Profiler".to_owned()]));
    shell.run("memory-profiler.attach", &[("process", "31")]);
    shell.wait_until(|waiting| waiting.state("/takeSnapshot/isEnabled") == true);
    assert_eq!(end_of_snapshot(&shell, &[]), "complete");
}

/// Covers MEMPROF-028, MEMPROF-039 and MEMPROF-124: also when the program that is debugged was chosen in the list while its document was open, no document says
/// after its end that it can still be asked (finding 2 of the sweep of the Memory Profiler).
#[test]
fn attach_when_the_debugged_program_has_a_document_already_should_leave_none_that_misses_its_end() {
    // Arrange
    let shell = shell_with_programs();
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);
    shell.run("debug.memory-profiler", &[]);
    shell.open_with_programs(3);

    // Act
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell.computer.end_program(30);
    shell.debugger_tells([DebuggedProgramEvent::SessionEnded]);

    // Assert
    let mut connections = Vec::new();
    for _ in 0..shell.titles().len() {
        connections.push(shell.state("/session/connection"));
        shell.run("window.close-document", &[]);
    }
    assert!(connections.contains(&json!("ended")) && !connections.contains(&json!("attached")), "{connections:?}");
}

/// Covers MEMPROF-010, MEMPROF-020, MEMPROF-028 and MEMPROF-037.
#[test]
fn run_when_a_program_is_debugged_should_use_it_and_follow_its_pauses() {
    // Arrange
    let shell = shell_with_programs();
    shell.debugger_tells([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::ProcessKnown { process_id: 30 }, DebuggedProgramEvent::Ran { step: None }]);

    // Act
    shell.run("debug.memory-profiler", &[]);
    let begun = (shell.state("/session/process"), shell.state("/session/origin"), shell.state("/takeSnapshot/isEnabled"));
    shell.debugger_tells([DebuggedProgramEvent::Paused { reason: PauseReason::Breakpoint, thread_id: None }]);
    let paused = (shell.state("/takeSnapshot/isEnabled"), shell.state("/takeSnapshot/reason"), shell.state("/session/connection"));
    shell.debugger_tells([DebuggedProgramEvent::Ran { step: None }]);
    let running = shell.state("/takeSnapshot/isEnabled");
    let detached = shell.run("memory-profiler.detach", &[]);
    shell.debugger_tells([DebuggedProgramEvent::SessionEnded]);

    // Assert
    assert_eq!(begun, (json!(30), json!("debugged"), json!(true)));
    assert!(paused.0 == false && paused.1.as_str().is_some_and(|reason| reason.contains("paused")) && paused.2 == "attached", "{paused:?}");
    assert_eq!(running, true);
    assert!(matches!(detached, CommandOutcome::Failed { .. }), "{detached:?}");
    assert_eq!((shell.state("/session/connection"), shell.titles().len()), (json!("ended"), 1));
}
