//! Integration tests for the views of one object beside What Holds It (MEMPROF-080 to MEMPROF-083).

use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{ObjectAddress, RuntimeTypeId, ToldObject, fixtures::FakeHeapStep};
use serde_json::{Value, json};

use crate::{
    held_objects::{open_object, with_held_array, with_objects_of},
    profiler_shell::{ProfilerShell, grown_heap},
};

/// Returns the names of the rows in view with their levels.
fn levels(shell: &ProfilerShell) -> Vec<(Value, Value)> {
    shell.column("address").into_iter().zip(shell.column("level")).collect()
}

/// Covers MEMPROF-080, MEMPROF-081 and MEMPROF-140: the list refers to the delegate and to the array, and the delegate to the array too.
#[test]
fn run_when_refers_to_is_shown_should_list_the_objects_as_a_tree() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-0");
    open_object(&shell, "0x2000");

    // Act
    let outcome = shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();
    let closed = levels(&shell);
    let delegate = shell.rows(0, 10).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let row = delegate.iter().find(|row| row.get("address") == Some(&json!("0x2020"))).and_then(|row| row.get("row")).cloned().unwrap_or_default();
    shell.run("memory-profiler.toggle-row", &[("row", row.as_str().unwrap_or_default())]);
    shell.settle();

    // Assert
    assert_eq!((outcome, closed), (CommandOutcome::Completed, vec![(json!("0x3000"), json!(0)), (json!("0x2020"), json!(0))]));
    assert_eq!(levels(&shell), [(json!("0x3000"), json!(0)), (json!("0x2020"), json!(0)), (json!("0x3000"), json!(1))]);
}

/// Covers MEMPROF-082: the array is referred to by the list and by the delegate.
#[test]
fn run_when_referred_to_by_is_shown_should_list_the_holders() {
    // Arrange
    let shell = with_held_array();

    // Act
    shell.run("memory-profiler.show-referred-to-by", &[]);
    shell.settle();
    let leaf = shell.run("memory-profiler.toggle-row", &[("row", "node-999")]);

    // Assert
    let mut addresses: Vec<_> = shell.column("address").iter().filter_map(|address| address.as_str().map(str::to_owned)).collect();
    addresses.sort();
    assert_eq!((addresses, shell.column("references")), (vec!["0x2000".to_owned(), "0x2020".to_owned()], vec![json!(1), json!(1)]));
    assert!(matches!(leaf, CommandOutcome::Failed { .. }), "{leaf:?}");
}

/// Covers MEMPROF-081: more than a thousand references stand in groups.
#[test]
fn run_when_an_object_has_many_references_should_group_them_by_a_thousand() {
    // Arrange
    let array = ToldObject { address: ObjectAddress::new(0x60_000), size: 12_000, type_id: RuntimeTypeId::new(0x12), reference_count: 1_500 };
    let steps = [FakeHeapStep::Objects(2, vec![array]), FakeHeapStep::References(2, vec![ObjectAddress::new(0x3000); 1_500])];
    let shell = with_objects_of(&FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end), "type-2");
    open_object(&shell, "0x60000");

    // Act
    shell.run("memory-profiler.show-refers-to", &[]);
    shell.settle();
    let names = shell.column("name");
    shell.run("memory-profiler.toggle-row", &[("row", "node-1")]);
    shell.settle();

    // Assert
    assert_eq!(names, ["References 1 to 1,000", "References 1,001 to 1,500"]);
    assert_eq!(shell.column("references"), [json!(1_000), json!(500), json!(500)]);
}

/// Covers MEMPROF-083: a path goes from the object to the one that a root holds, with the root at the end.
#[test]
fn run_when_paths_are_shown_should_go_from_the_object_to_a_root() {
    // Arrange
    let shell = with_held_array();

    // Act
    shell.run("memory-profiler.show-paths", &[]);
    shell.settle();
    let addresses = shell.column("address");
    let next = shell.run("memory-profiler.next-path", &[]);

    // Assert
    assert_eq!((shell.state("/view"), shell.state("/path")), (json!("paths"), json!({ "place": 0, "count": 1 })));
    assert_eq!(addresses, [json!("0x3000"), json!("0x2000"), json!("")]);
    assert!(!matches!(next, CommandOutcome::Completed), "the only root holds the list: {next:?}");
}

/// Covers MEMPROF-083: merged, the object is the first row and what leads to the roots is below it.
#[test]
fn run_when_the_paths_are_merged_should_begin_with_the_object() {
    // Arrange
    let shell = with_held_array();

    // Act
    shell.run("memory-profiler.show-merged-paths", &[]);
    shell.settle();
    let rows = shell.rows(0, 10);

    // Assert
    assert_eq!((rows.pointer("/table"), rows.pointer("/rows/0/isOpen")), (Some(&json!("merged-paths")), Some(&json!(true))));
    // The fixture has ten roots, which all hold the list.
    assert_eq!((rows.pointer("/rows/0/roots"), rows.pointer("/rows/1/level")), (Some(&json!(10)), Some(&json!(1))));
}

/// Covers MEMPROF-064 and MEMPROF-083: without an object there are no such views.
#[test]
fn run_when_no_object_was_opened_should_be_refused() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let commands = ["memory-profiler.show-refers-to", "memory-profiler.show-referred-to-by", "memory-profiler.show-paths", "memory-profiler.show-merged-paths"];

    // Act
    let outcomes = commands.map(|id| shell.run(id, &[]));

    // Assert
    assert!(outcomes.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed)), "{outcomes:?}");
    assert_eq!(shell.state("/view"), "objects");
}
