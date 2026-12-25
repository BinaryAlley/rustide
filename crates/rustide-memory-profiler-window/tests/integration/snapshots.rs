//! Integration tests for the snapshots of a session: taking them, how far one is, canceling, renaming, deleting and what is missing.

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, ToldGeneration,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use serde_json::{Value, json};

use crate::profiler_shell::{grown_heap, profiling};

/// Covers MEMPROF-030 to MEMPROF-034 and MEMPROF-141.
#[test]
fn run_when_a_snapshot_is_taken_should_show_its_sizes_and_what_has_changed_since_the_one_before() {
    // Arrange
    let with_size = |mut steps: Vec<FakeHeapStep>, length| {
        let stretch = ToldGeneration { part: HeapPart::Generation2, start: ObjectAddress::new(0x2000), length };
        let end = steps.iter().position(FakeHeapStep::is_collection_end).unwrap_or(steps.len());
        steps.insert(end, FakeHeapStep::Generation(stretch));
        steps
    };
    let shell = profiling(&with_size(FakeHeapStep::small_heap(), 200_100));

    // Act
    let outcome = shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&with_size(grown_heap(), 201_300)));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    let first = shell.state("/snapshots/0");
    let expected = json!({ "processBytes": 50_000_000, "heapBytes": 200_100, "objectBytes": 200_056, "objects": 3 });
    assert_eq!((first.get("name"), first.get("state"), first.get("sizes")), (Some(&json!("Snapshot 1")), Some(&json!("complete")), Some(&expected)));
    assert_eq!(
        (first.get("progress"), first.get("problem"), first.get("changes"), first.get("canOpen")),
        (Some(&Value::Null), Some(&Value::Null), Some(&Value::Null), Some(&json!(true)))
    );
    assert!(first.get("standstill").is_some_and(Value::is_string), "{first}");
    let second = shell.state("/snapshots/1");
    assert_eq!((second.get("name"), second.pointer("/sizes/objects")), (Some(&json!("Snapshot 2")), Some(&json!(4))));
    let changes = json!({ "processBytes": 0, "heapBytes": 1_200, "objectBytes": 1_000, "objects": 1 });
    assert_eq!(second.get("changes"), Some(&changes));
}

/// Covers MEMPROF-031, MEMPROF-033, MEMPROF-034, MEMPROF-035 and MEMPROF-039.
#[test]
fn run_when_a_snapshot_is_being_worked_on_should_show_how_far_it_is_until_it_is_canceled() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.hold_memory_question(1);

    // Act
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/progress/stage") == "readingObjects");
    let working = shell.state("/snapshots/0");
    let (can_take, reason) = (shell.state("/takeSnapshot/isEnabled"), shell.state("/takeSnapshot/reason"));
    let another = shell.run("memory-profiler.take-snapshot", &[]);
    let id = working.get("snapshot").map_or_default(ToString::to_string);
    let outcome = shell.run("memory-profiler.cancel-snapshot", &[("snapshot", &id)]);
    let left = shell.state("/snapshots");
    shell.computer.answer_memory_question();
    shell.wait_until(|waiting| waiting.state("/takeSnapshot/isEnabled") == true);
    shell.run("memory-profiler.take-snapshot", &[]);

    // Assert
    assert_eq!((working.get("state"), working.get("canOpen"), working.get("sizes")), (Some(&json!("working")), Some(&json!(false)), Some(&Value::Null)));
    assert!(working.pointer("/progress/text").is_some_and(|text| text.as_str().is_some_and(|words| !words.is_empty())), "{working}");
    assert!(can_take == false && reason.is_string(), "{can_take} {reason}");
    assert!(matches!((&another, &outcome), (CommandOutcome::Failed { .. }, CommandOutcome::Completed)), "{another:?} {outcome:?}");
    assert_eq!((left, shell.state("/snapshots/0/name")), (json!([]), json!("Snapshot 1")));
}

/// Covers MEMPROF-034: the snapshot can be opened while the retained sizes are still being worked out, and they appear in the open table.
#[test]
fn run_when_the_types_are_counted_should_open_the_snapshot_before_its_retained_sizes_are_known() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.hold_memory_question(3);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/canOpen") == true);

    // Act
    shell.open_snapshot(0);
    let (early, bytes) = (shell.column("retained-bytes"), shell.column("bytes"));
    shell.computer.answer_memory_question();
    shell.wait_until(|waiting| waiting.column("retained-bytes").first().is_some_and(Value::is_number));

    // Assert
    assert_eq!((early, bytes), (vec![Value::Null; 4], vec![json!(200_056), json!(200_000), json!(32), json!(24)]));
    assert_eq!(shell.column("retained-bytes"), [200_056, 200_056, 200_000, 24]);
}

/// Covers MEMPROF-039: all sessions together work on one snapshot at a time, and each shows it.
#[test]
fn run_when_another_session_works_on_a_snapshot_should_wait_with_a_reason() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.add_program(31, "Bank", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    shell.computer.hold_memory_question(1);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/progress/stage") == "readingObjects");

    // Act
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "31")]);
    let busy = (shell.state("/takeSnapshot/isEnabled"), shell.state("/takeSnapshot/reason"), shell.state("/session/connection"));
    shell.computer.answer_memory_question();
    shell.wait_until(|waiting| waiting.state("/takeSnapshot/isEnabled") == true);

    // Assert
    assert!(busy.0 == false && busy.1.is_string() && busy.2 == "attached", "{busy:?}");
    assert_eq!(shell.state("/session/name"), "Bank");
}

/// Covers MEMPROF-031: renaming in place, which an empty name leaves as it was.
#[test]
fn run_when_a_snapshot_is_renamed_should_take_the_new_name() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let id = shell.snapshot_id(0);

    // Act
    shell.run("memory-profiler.begin-rename", &[("snapshot", &id)]);
    let renaming = shell.state("/snapshots/0/isRenaming");
    shell.run("memory-profiler.rename-snapshot", &[("snapshot", &id), ("name", "  Before the order  ")]);
    let named = (shell.state("/snapshots/0/name"), shell.state("/snapshots/0/isRenaming"));
    shell.run("memory-profiler.begin-rename", &[("snapshot", &id)]);
    shell.run("memory-profiler.cancel-rename", &[]);
    let canceled = shell.state("/snapshots/0/isRenaming");
    shell.run("memory-profiler.rename-snapshot", &[("snapshot", &id), ("name", " ")]);

    // Assert
    assert_eq!((renaming, named, canceled), (json!(true), (json!("Before the order"), json!(false)), json!(false)));
    assert_eq!(shell.state("/snapshots/0/name"), "Before the order");
}

/// Covers MEMPROF-038: a snapshot is deleted only after a question, and what was shown of it goes too.
#[test]
fn run_when_a_snapshot_is_deleted_should_ask_first() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    let id = shell.snapshot_id(0);

    // Act
    shell.answer(&shell.run("memory-profiler.delete-snapshot", &[("snapshot", &id)]), "cancel");
    let kept = (shell.state("/snapshots/0/name"), shell.state("/view"));
    shell.answer(&shell.run("memory-profiler.delete-snapshot", &[("snapshot", &id)]), "delete");

    // Assert
    assert_eq!(kept, (json!("Snapshot 1"), json!("types")));
    assert_eq!((shell.state("/snapshots"), shell.state("/view"), shell.rows(0, 1)), (json!([]), Value::Null, Value::Null));
}

/// Covers MEMPROF-036 and MEMPROF-039: one that failed says why, can be deleted without a question, and another can be tried.
#[test]
fn run_when_a_snapshot_fails_should_say_why_and_offer_another_try() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::refusing(7));

    // Act
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let failed = shell.state("/snapshots/0");
    let id = shell.snapshot_id(0);
    let opened = shell.run("memory-profiler.open-snapshot", &[("snapshot", &id)]);
    let deleted = shell.run("memory-profiler.delete-snapshot", &[("snapshot", &id)]);
    let left = shell.state("/snapshots");
    let again = shell.run("memory-profiler.take-snapshot", &[]);

    // Assert
    assert_eq!((failed.get("state"), failed.get("canOpen"), failed.get("canRetry")), (Some(&json!("failed")), Some(&json!(false)), Some(&json!(true))));
    assert!(failed.get("problem").is_some_and(Value::is_string), "{failed}");
    assert!(matches!((&opened, &deleted), (CommandOutcome::Failed { .. }, CommandOutcome::Completed)), "{opened:?} {deleted:?}");
    assert!(matches!(again, CommandOutcome::Completed), "{again:?}");
    assert_eq!((left, shell.state("/snapshots/0/name")), (json!([]), json!("Snapshot 2")));
}

/// Covers MEMPROF-125.
#[test]
fn run_when_memory_is_missing_for_the_retained_sizes_should_offer_to_work_them_out_all_the_same() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.set_free_memory([u64::MAX, u64::MAX, 512 * 1024 * 1024]);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let without = shell.state("/snapshots/0");
    let id = shell.snapshot_id(0);

    // Act
    let outcome = shell.run("memory-profiler.work-out-retained-sizes", &[("snapshot", &id)]);
    shell.settle();
    let again = shell.run("memory-profiler.work-out-retained-sizes", &[("snapshot", &id)]);

    // Assert
    assert_eq!((without.get("state"), without.get("canOpen")), (Some(&json!("withoutRetainedSizes")), Some(&json!(true))));
    assert!(without.get("problem").is_some_and(Value::is_string), "{without}");
    assert!(matches!((&outcome, &again), (CommandOutcome::Completed, CommandOutcome::Failed { .. })), "{outcome:?} {again:?}");
    assert_eq!(shell.state("/snapshots/0/state"), "complete");
}

/// Covers MEMPROF-028: the snapshots of a program that has ended stay and can be looked at.
#[test]
fn run_when_the_program_has_ended_should_keep_its_snapshots() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Act
    shell.computer.end_program(30);
    shell.wait_until(|waiting| waiting.state("/session/connection") == "ended");
    shell.open_snapshot(0);

    // Assert
    assert_eq!((shell.column("name").len(), shell.state("/takeSnapshot/isEnabled")), (4, json!(false)));
}

/// Wrong arguments are refused with what is wrong.
#[test]
fn run_when_there_is_no_such_snapshot_should_refuse() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let commands = [
        "memory-profiler.open-snapshot",
        "memory-profiler.cancel-snapshot",
        "memory-profiler.delete-snapshot",
        "memory-profiler.begin-rename",
        "memory-profiler.rename-snapshot",
        "memory-profiler.work-out-retained-sizes",
        "memory-profiler.choose-snapshot",
    ];

    for command in commands {
        for arguments in [&[][..], &[("snapshot", "first"), ("name", "a")], &[("snapshot", "99"), ("name", "a")]] {
            // Act
            let outcome = shell.run(command, arguments);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {arguments:?}: {outcome:?}");
        }
    }
}
