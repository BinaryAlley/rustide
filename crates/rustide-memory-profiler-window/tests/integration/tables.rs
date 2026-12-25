//! Integration tests for what the tables show of the snapshots: the types, the objects of a type, and how two snapshots differ.

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{
    ObjectAddress, RuntimeTypeId, ToldObject,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use serde_json::{Value, json};

use crate::profiler_shell::{ProfilerShell, grown_heap, profiling};

/// Returns the shell with a session that has a snapshot, which is open.
fn with_open_snapshot() -> ProfilerShell {
    let shell = profiling(&grown_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell
}

/// Returns the shell with a session that has two snapshots, of which the second has an array of 1,000 bytes more.
fn with_two_snapshots() -> ProfilerShell {
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&grown_heap()));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell
}

/// Covers MEMPROF-050, MEMPROF-051, MEMPROF-053, MEMPROF-140, MEMPROF-141 and MEMPROF-143.
#[test]
fn run_when_a_snapshot_is_opened_should_list_its_types_with_what_they_retain() {
    // Arrange
    let shell = with_open_snapshot();

    // Act
    let rows = shell.rows(0, 10);

    // Assert
    assert_eq!((shell.state("/view"), shell.state("/subject/snapshot")), (json!("types"), shell.state("/snapshots/0/snapshot")));
    assert_eq!((rows.get("table"), rows.get("rowCount")), (Some(&json!("types")), Some(&json!(4))));
    assert_eq!(shell.column("row"), ["total", "type-0", "type-2", "type-1"]);
    let array = rows.pointer("/rows/2").cloned().unwrap_or_default();
    let expected = json!({ "row": "type-2", "name": "Order[]", "namespace": "Shop", "full-name": "Shop.Order[]", "objects": 2, "bytes": 201_000, "retained-bytes": 200_000 });
    assert_eq!(array, expected);
    // What nothing holds counts in the objects and bytes, but retains nothing.
    assert_eq!((rows.pointer("/rows/0/bytes"), rows.pointer("/rows/0/retained-bytes")), (Some(&json!(201_056)), Some(&json!(200_056))));
    assert!(shell.state("/line").as_str().is_some_and(|line| line.contains("Snapshot 1")));
}

/// Covers MEMPROF-062: the filter finds parts of names and capitals, and the namespace when the name has nothing.
#[test]
fn run_when_the_types_are_filtered_should_keep_those_that_match_and_the_sum_of_all() {
    // Arrange
    let shell = with_open_snapshot();
    let all = shell.rows(0, 1).pointer("/rows/0").cloned();

    // Act
    shell.run("memory-profiler.filter", &[("text", "ord*]")]);

    // Assert
    assert_eq!((shell.column("row"), shell.rows(0, 1).pointer("/rows/0").cloned()), (vec![json!("total"), json!("type-2")], all));
}

/// Covers MEMPROF-052, MEMPROF-055 and MEMPROF-062.
#[test]
fn run_when_a_type_is_opened_should_list_its_objects_sorted_by_what_they_retain() {
    // Arrange
    let shell = with_open_snapshot();
    let without = shell.run("memory-profiler.open-type", &[]);
    shell.run("memory-profiler.select-row", &[("row", "type-2")]);

    // Act
    let outcome = shell.run("memory-profiler.open-type", &[]);
    let opened = shell.rows(0, 10);
    shell.run("memory-profiler.sort", &[("column", "bytes"), ("direction", "up")]);
    let smallest_first = shell.column("address");
    shell.run("memory-profiler.filter", &[("text", "0x3")]);
    let found = shell.column("address");
    shell.run("memory-profiler.show-types", &[]);

    // Assert
    assert!(matches!((&without, &outcome), (CommandOutcome::Failed { .. }, CommandOutcome::Completed)), "{without:?} {outcome:?}");
    assert_eq!((opened.get("table"), opened.get("rowCount")), (Some(&json!("objects")), Some(&json!(2))));
    let first = opened.pointer("/rows/0").cloned().unwrap_or_default();
    assert_eq!((first.get("address"), first.get("bytes"), first.get("retained-bytes")), (Some(&json!("0x3000")), Some(&json!(200_000)), Some(&json!(200_000))));
    assert_eq!((smallest_first, found), (vec![json!("0x50000"), json!("0x3000")], vec![json!("0x3000")]));
    assert_eq!((shell.state("/view"), shell.rows(0, 1).get("selectedRow").cloned()), (json!("types"), Some(json!("type-2"))));
    shell.run("memory-profiler.show-objects", &[]);
    assert_eq!((shell.state("/view"), shell.state("/table/filter")), (json!("objects"), json!("0x3")));
}

/// Covers MEMPROF-040 and MEMPROF-041: the older snapshot comes first whichever was chosen first, and a third takes the place of the first.
#[test]
fn run_when_two_snapshots_are_compared_should_list_what_has_grown() {
    // Arrange
    let shell = with_two_snapshots();
    let (older, newer) = (shell.snapshot_id(0), shell.snapshot_id(1));
    let early = shell.run("memory-profiler.compare", &[]);

    // Act
    shell.run("memory-profiler.choose-snapshot", &[("snapshot", &newer)]);
    shell.run("memory-profiler.choose-snapshot", &[("snapshot", &older)]);
    let chosen = (shell.state("/snapshots/0/isChosen"), shell.state("/snapshots/1/isChosen"));
    let outcome = shell.run("memory-profiler.compare", &[]);
    shell.settle();
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(4)));

    // Assert
    assert!(matches!((&early, &outcome), (CommandOutcome::Failed { .. }, CommandOutcome::Completed)), "{early:?} {outcome:?}");
    assert_eq!((chosen, shell.state("/view")), ((json!(true), json!(true)), json!("comparison")));
    let rows = shell.rows(0, 2);
    let array = rows.pointer("/rows/1").cloned().unwrap_or_default();
    let numbers = ["objects-before", "objects-after", "objects-difference", "bytes-before", "bytes-after", "bytes-difference"];
    let row_of = |row: &Value| numbers.map(|column| row.get(column).and_then(Value::as_i64).unwrap_or(-1));
    assert_eq!((array.get("name"), row_of(&array)), (Some(&json!("Order[]")), [1, 2, 1, 200_000, 201_000, 1_000]));
    assert_eq!(rows.pointer("/rows/0").map(row_of), Some([3, 4, 1, 200_056, 201_056, 1_000]));
}

/// Covers MEMPROF-040.
#[test]
fn run_when_a_third_snapshot_is_chosen_should_let_go_of_the_first() {
    // Arrange
    let shell = with_two_snapshots();
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Act
    for place in 0..3 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    let third = [0, 1, 2].map(|place| shell.state(&format!("/snapshots/{place}/isChosen")));
    shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(2))]);
    let taken_back = shell.state("/snapshots/2/isChosen");
    shell.run("memory-profiler.clear-comparison", &[]);

    // Assert
    assert_eq!((third, taken_back), ([json!(false), json!(true), json!(true)], json!(false)));
    assert_eq!(shell.state("/snapshots/1/isChosen"), false);
}

/// Covers MEMPROF-042: from the comparison to the objects of a type in either snapshot; a type that one of them does not have is no link.
#[test]
fn run_when_a_number_of_a_comparison_is_opened_should_list_the_objects_of_that_snapshot() {
    // Arrange
    let shell = with_two_snapshots();
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(4)));
    let row = shell.column("row").get(1).and_then(Value::as_str).unwrap_or_default().to_owned();

    // Act
    let mut counts = Vec::new();
    for side in ["before", "after"] {
        shell.run("memory-profiler.open-type", &[("row", &row), ("side", side)]);
        counts.push((shell.state("/subject/snapshot"), shell.rows(0, 0).get("rowCount").cloned().unwrap_or_default()));
        shell.run("memory-profiler.show-comparison", &[]);
    }
    let wrong = shell.run("memory-profiler.open-type", &[("row", &row), ("side", "left")]);

    // Assert
    let snapshots = [0, 1].map(|place| shell.state(&format!("/snapshots/{place}/snapshot")));
    assert_eq!(counts, [(snapshots[0].clone(), json!(1)), (snapshots[1].clone(), json!(2))]);
    assert!(matches!(wrong, CommandOutcome::Failed { .. }), "{wrong:?}");
}

/// Covers MEMPROF-042: when the newer snapshot has no objects of the type, its row opens those of the older one.
#[test]
fn run_when_the_newer_snapshot_has_none_of_a_type_should_open_those_of_the_older_one() {
    // Arrange
    let gone = ToldObject { address: ObjectAddress::new(0x60_000), size: 64, type_id: RuntimeTypeId::new(0x13), reference_count: 0 };
    let shell = profiling(&FakeHeapStep::small_heap_with(&[FakeHeapStep::Objects(2, vec![gone])], FakeHeapStep::is_collection_end));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(5)));
    // The largest growth is on top, so the only type that has shrunk is the last one.
    let row = shell.column("row").last().and_then(Value::as_str).unwrap_or_default().to_owned();

    // Act
    let outcome = shell.run("memory-profiler.open-type", &[("row", &row)]);

    // Assert
    shell.settle();
    assert_eq!((outcome, shell.state("/subject/snapshot")), (CommandOutcome::Completed, shell.state("/snapshots/0/snapshot")));
    assert_eq!(shell.column("address"), ["0x60000"]);
}

/// Covers MEMPROF-038: with a snapshot its comparison goes too.
#[test]
fn run_when_a_compared_snapshot_is_deleted_should_drop_the_comparison() {
    // Arrange
    let shell = with_two_snapshots();
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.settle();

    // Act
    shell.answer(&shell.run("memory-profiler.delete-snapshot", &[("snapshot", &shell.snapshot_id(0))]), "delete");

    // Assert
    assert_eq!((shell.state("/comparison"), shell.state("/view"), shell.state("/snapshots/0/isChosen")), (Value::Null, Value::Null, json!(true)));
}
