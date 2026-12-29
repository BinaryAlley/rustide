//! Integration tests for the trail and for the sets of objects that are opened from it (MEMPROF-060, MEMPROF-063, MEMPROF-064, MEMPROF-077).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    held_objects::with_objects_of,
    profiler_shell::{ProfilerShell, grown_heap},
    profiler_window::{click, draw, open_window},
};

/// Returns what the blocks of the trail have in `field`, from top to bottom.
fn trail(shell: &ProfilerShell, field: &str) -> Vec<Value> {
    let blocks = shell.state("/trail").as_array().cloned().unwrap_or_default();
    blocks.iter().map(|block| block.get(field).cloned().unwrap_or_default()).collect()
}

/// Covers MEMPROF-060 and MEMPROF-140: the trail says how the user came to the present subject, and a block above it is shown again as it was left.
#[test]
fn run_when_a_block_above_is_opened_should_show_it_as_it_was_left() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let names = trail(&shell, "name");
    let block = trail(&shell, "block").first().cloned().unwrap_or_default().to_string();

    // Act
    let outcome = shell.run("memory-profiler.open-block", &[("block", &block)]);
    let below = trail(&shell, "isBelowPresent");
    let view = shell.state("/view");
    shell.run("memory-profiler.back", &[]);

    // Assert
    assert_eq!((outcome, view, below), (CommandOutcome::Completed, json!("types"), vec![json!(false), json!(true)]));
    assert_eq!(names.first(), Some(&json!("Snapshot 1")));
    assert!(names.get(1).and_then(Value::as_str).is_some_and(|name| name.contains("Shop.Order[]")), "{names:?}");
    assert_eq!((shell.state("/view"), trail(&shell, "objects")), (json!("objects"), vec![json!(4), json!(2)]));
    assert_eq!((shell.state("/canGoBack"), shell.state("/canGoForward")), (json!(true), json!(true)));
}

/// Covers MEMPROF-060: numbers that no block has, and Forward without a way, are refused.
#[test]
fn run_when_there_is_no_such_block_should_be_refused() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    let outcomes = [
        shell.run("memory-profiler.open-block", &[("block", "999")]),
        shell.run("memory-profiler.open-block", &[("block", "first")]),
        shell.run("memory-profiler.open-block", &[]),
        shell.run("memory-profiler.forward", &[]),
    ];

    // Assert
    assert!(outcomes.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed)), "{outcomes:?}");
    assert_eq!(shell.state("/view"), "objects");
}

/// Covers MEMPROF-063 and MEMPROF-064: what an object retains opens as a set with its types, its objects and its generations.
#[test]
fn run_when_what_an_object_retains_is_opened_should_list_its_types() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-0");

    // Act
    let outcome = shell.run("memory-profiler.open-retained", &[("row", "object-0")]);
    shell.settle();
    let total = shell.rows(0, 1).pointer("/rows/0").cloned().unwrap_or_default();
    let types = (shell.state("/view"), total.get("objects").cloned(), total.get("bytes").cloned());
    shell.run("memory-profiler.show-objects", &[]);
    shell.settle();
    let addresses = shell.column("address");

    // Assert
    assert_eq!((outcome, types), (CommandOutcome::Completed, (json!("types"), Some(json!(3)), Some(json!(200_056)))));
    assert_eq!((addresses.len(), addresses.contains(&json!("0x50000"))), (3, false), "what nothing holds does not belong to it: {addresses:?}");
    assert_eq!(trail(&shell, "objects").last(), Some(&json!(3)));
}

/// Covers MEMPROF-064: a set with one object opens that object.
#[test]
fn run_when_an_object_retains_only_itself_should_open_the_object() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    shell.run("memory-profiler.open-retained", &[("row", "object-2")]);
    shell.settle();

    // Assert
    assert_eq!((shell.state("/view"), shell.state("/subject/address")), (json!("what-holds-it"), json!("0x3000")));
}

/// Covers MEMPROF-063: a whole snapshot retains nothing else, and a row that is not there is none.
#[test]
fn run_when_there_is_nothing_to_open_should_say_why() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let unknown = shell.run("memory-profiler.open-retained", &[("row", "object-999")]);
    shell.run("memory-profiler.show-types", &[]);

    // Act
    let whole = shell.run("memory-profiler.open-retained", &[]);

    // Assert
    assert!(matches!((&unknown, &whole), (CommandOutcome::Failed { .. }, CommandOutcome::Failed { .. })), "{unknown:?} {whole:?}");
    assert_eq!((shell.state("/view"), shell.state("/isOpening")), (json!("types"), json!(false)));
}

/// Covers MEMPROF-064 and MEMPROF-077: the parts of the heap list how many objects of the set they have, and one of them opens as a set.
#[test]
fn run_when_a_generation_is_opened_should_show_its_objects() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    shell.run("memory-profiler.show-generations", &[]);
    shell.settle();
    let rows = shell.column("row");
    let sorted = shell.run("memory-profiler.sort", &[("column", "objects"), ("direction", "down")]);

    // Act
    // The runtime of the fixture tells no stretches, so that all objects are outside of the known parts.
    let outcome = shell.run("memory-profiler.open-generation", &[("row", "generation-5")]);
    shell.settle();

    // Assert
    assert!(rows.contains(&json!("generation-5")) && matches!(sorted, CommandOutcome::Failed { .. }), "{rows:?} {sorted:?}");
    assert_eq!((outcome, shell.state("/view")), (CommandOutcome::Completed, json!("types")));
    assert_eq!(trail(&shell, "objects"), [json!(4), json!(2), json!(2)]);
}

/// Covers MEMPROF-060 and MEMPROF-063: the blocks are drawn, a click goes to one, and the present one has the button.
#[test]
fn simulate_click_when_a_block_is_clicked_should_go_to_it() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let mut window = open_window(&shell);
    let button = window.debug_bounds("memory-profiler.open-retained-present");

    // Act
    click(&mut window, "memory-profiler-block-1", MouseButton::Left, 1);
    draw(&mut window);

    // Assert
    assert!(button.is_some(), "the objects of a type can be opened with what they retain");
    assert_eq!(shell.state("/view"), "types");
    assert!(window.debug_bounds("memory-profiler.open-retained-present").is_none(), "a whole snapshot has no such button");
}
