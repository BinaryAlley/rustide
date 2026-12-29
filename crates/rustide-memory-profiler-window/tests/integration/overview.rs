//! Integration tests for the first view of a snapshot (MEMPROF-065 to MEMPROF-068).

use gpui::MouseButton;
use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::json;

use crate::{
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, open_window},
};

/// Returns the shell with a snapshot whose first view is shown.
fn with_overview() -> ProfilerShell {
    let shell = profiling(&grown_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.run("memory-profiler.open-snapshot", &[("snapshot", &shell.snapshot_id(0))]);
    shell.settle();
    shell
}

/// Covers MEMPROF-065, MEMPROF-066, MEMPROF-067 and MEMPROF-141: a snapshot opens with its overview, which names what is largest and what it has found.
#[test]
fn run_when_a_snapshot_is_opened_should_show_what_is_largest() {
    // Act
    let shell = with_overview();

    // Assert
    assert_eq!((shell.state("/view"), shell.state("/table")), (json!("overview"), json!(null)));
    let types = shell.state("/overview/figures/largestTypes");
    assert_eq!(
        (types.pointer("/bytes"), types.pointer("/parts/0/row"), types.pointer("/parts/0/bytes")),
        (Some(&json!(201_056)), Some(&json!("type-2")), Some(&json!(201_000)))
    );
    let retained = shell.state("/overview/figures/largestRetained");
    // The list holds all the others, so that it is the only one that no other object holds alone.
    assert_eq!((retained.pointer("/bytes"), retained.pointer("/parts/0/row")), (Some(&json!(200_056)), Some(&json!("type-0"))));
    assert_eq!(shell.state("/overview/figures/waitingForFinalizer/objects"), 0);
}

/// Covers MEMPROF-066 and MEMPROF-067: a type and an object open from the overview by the names that it gives them.
#[test]
fn run_when_a_row_of_the_overview_is_opened_should_open_it() {
    // Arrange
    let shell = with_overview();
    let unknown = shell.run("memory-profiler.open-type", &[("row", "type-999")]);
    let without = shell.run("memory-profiler.open-type", &[]);

    // Act
    shell.run("memory-profiler.open-type", &[("row", "type-2")]);
    shell.settle();
    let of_type = (shell.state("/view"), shell.rows(0, 1).get("rowCount").cloned());
    shell.run("memory-profiler.back", &[]);
    shell.run("memory-profiler.open-object", &[("row", "object-2")]);
    shell.settle();

    // Assert
    assert!(matches!((&unknown, &without), (CommandOutcome::Failed { .. }, CommandOutcome::Failed { .. })), "{unknown:?} {without:?}");
    assert_eq!(of_type, (json!("objects"), Some(json!(2))));
    assert_eq!(shell.state("/subject/address"), "0x3000");
}

/// Covers MEMPROF-067 and MEMPROF-068: a finding without objects opens nothing and says so.
#[test]
fn run_when_nothing_waits_for_a_finalizer_should_say_so() {
    // Arrange
    let shell = with_overview();

    // Act
    shell.run("memory-profiler.open-waiting-for-finalizer", &[]);
    shell.settle();

    // Assert
    assert_eq!(shell.state("/view"), "overview");
    assert!(shell.state("/notice").as_str().is_some_and(|text| !text.is_empty()));
}

/// Covers MEMPROF-006 and MEMPROF-067: what is not built is registered without a handler, so that its controls are red.
#[test]
fn is_implemented_when_a_view_is_not_built_should_be_false() {
    // Arrange
    let shell = with_overview();
    let missing = [
        "memory-profiler.show-dominators",
        "memory-profiler.show-similar-retention",
        "memory-profiler.group-by-assembly",
        "memory-profiler.group-by-interface",
        "memory-profiler.filter-value-types",
        "memory-profiler.filter-solution-types",
        "memory-profiler.open-equal-strings",
        "memory-profiler.open-nearly-empty-arrays",
        "memory-profiler.open-event-handlers",
        "memory-profiler.open-bindings",
    ];

    // Act
    let built: Vec<_> = missing.into_iter().filter(|id| shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)))).collect();

    // Assert
    assert!(built.is_empty(), "{built:?}");
}

/// Covers MEMPROF-065, MEMPROF-066 and MEMPROF-068: the parts are drawn from top to bottom, and a click on a type opens it.
#[test]
fn simulate_click_when_a_type_of_the_ring_is_clicked_should_open_its_objects() {
    // Arrange
    let shell = with_overview();
    let mut window = open_window(&shell);
    let places = ["memory-profiler-largest-types", "memory-profiler-heap", "memory-profiler-finalizers"]
        .map(|name| window.debug_bounds(name).map(|bounds| bounds.top()));
    let is_ordered = places.iter().all(Option::is_some) && places.is_sorted();

    // Act
    click(&mut window, "memory-profiler.open-type-types-type-2", MouseButton::Left, 1);
    draw(&mut window);

    // Assert
    assert!(is_ordered, "{places:?}");
    assert_eq!((shell.state("/view"), shell.state("/subject/type")), (json!("objects"), json!("Shop.Order[]")));
}
