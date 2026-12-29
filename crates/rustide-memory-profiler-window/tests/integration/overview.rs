//! Integration tests for the first view of a snapshot (MEMPROF-065 to MEMPROF-068).

use gpui::{MouseButton, VisualTestContext, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_process_diagnostics::{ObjectAddress, RuntimeModuleId, RuntimeTypeId, ToldObject, ToldRoot, ToldRootKind, ToldType, fixtures::FakeHeapStep};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, open_window, resize, turn_wheel},
};

/// Returns the shell with a snapshot whose first view is shown.
pub(crate) fn with_overview() -> ProfilerShell {
    with_overview_of(&grown_heap())
}

/// Returns the shell with a snapshot of a program whose runtime tells `steps`, whose first view is shown.
fn with_overview_of(steps: &[FakeHeapStep]) -> ProfilerShell {
    let shell = profiling(steps);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.run("memory-profiler.open-snapshot", &[("snapshot", &shell.snapshot_id(0))]);
    shell.settle();
    shell
}

/// Returns the small heap with seven more objects, each of a type of its own with a long name and held by a local variable, so that both rings have more
/// types than they name.
fn heap_of_many_types() -> Vec<FakeHeapStep> {
    let address = |number: u64| ObjectAddress::new(0x60_000 + number * 0x1000);
    let type_id = |number: u64| RuntimeTypeId::new(0x100 + number);
    let told = |number: u64| ToldType {
        id: type_id(number),
        module_id: RuntimeModuleId::new(0x90),
        name: format!("Shop.Deliveries.DeliveryThatHasAnExceptionallyLongNameBecauseNobodyWantedToShortenIt{number}"),
        is_array: false,
        is_delegate: false,
        has_finalizer: false,
    };
    let object = |number: u64| ToldObject { address: address(number), size: 1_000 + number * 100, type_id: type_id(number), reference_count: 0 };
    let root = |number: u64| ToldRoot {
        object: address(number),
        kind: ToldRootKind::LocalVariable,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    };
    let steps = [
        FakeHeapStep::Types((0..7).map(told).collect()),
        FakeHeapStep::Objects(2, (0..7).map(object).collect()),
        FakeHeapStep::Roots(1, (0..7).map(root).collect()),
    ];
    FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end)
}

/// Checks the list beside the ring `ending`, whose parts are at `figure` in the state: each row has its size in one column and its name in all the room
/// behind that, without leaving the ring's part of the page.
fn check_list(shell: &ProfilerShell, window: &mut VisualTestContext, (ending, figure): (&str, &str), case: &str) {
    let parts = shell.state(&format!("/overview/figures/{figure}/parts")).as_array().cloned().unwrap_or_default();
    let named = parts.iter().filter_map(|part| part.get("row").and_then(Value::as_str));
    let rows: Vec<&str> = named.chain(["rest"]).collect();
    assert_eq!(rows.len(), 6, "{case}: {ending} names five types");
    let mut place = |name: String| window.debug_bounds(name.leak()).unwrap_or_default();
    let ring = place(format!("memory-profiler-largest-{ending}"));
    let sizes: Vec<_> = rows.iter().map(|row| place(format!("memory-profiler-size-{ending}-{row}"))).collect();
    let names: Vec<_> = rows.iter().map(|row| place(format!("memory-profiler-name-{ending}-{row}"))).collect();
    for ((row, size), name) in rows.iter().zip(&sizes).zip(&names) {
        assert!(size.right() <= name.left() && name.right() <= ring.right() + px(0.5), "{case}: {ending} {row}: {size:?} {name:?} in {ring:?}");
        assert!(name.size.width > size.size.width, "{case}: {ending} {row}: the name gets the room: {size:?} {name:?}");
    }
    assert!(sizes.windows(2).all(|pair| pair[0].right() == pair[1].right()), "{case}: {ending}: the sizes are one column: {sizes:?}");
    assert!(names.windows(2).all(|pair| pair[0].left() == pair[1].left()), "{case}: {ending}: the names are one column: {names:?}");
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
    let places = ["memory-profiler-largest-types", "memory-profiler-finalizers", "memory-profiler-heap"]
        .map(|name| window.debug_bounds(name).map(|bounds| bounds.top()));
    let is_ordered = places.iter().all(Option::is_some) && places.is_sorted();

    // Act
    click(&mut window, "memory-profiler.open-type-types-type-2", MouseButton::Left, 1);
    draw(&mut window);

    // Assert
    assert!(is_ordered, "{places:?}");
    assert_eq!((shell.state("/view"), shell.state("/subject/type")), (json!("objects"), json!("Shop.Order[]")));
}

/// Covers MEMPROF-066: the lists keep their columns at any width. Rings without room beside each other stand below each other, and in a very narrow document
/// each list stands below its ring.
#[test]
fn render_when_the_document_gets_narrower_should_put_the_rings_below_each_other() {
    // Arrange
    let shell = with_overview_of(&heap_of_many_types());
    let mut window = open_window(&shell);
    let first = shell.state("/overview/figures/largestTypes/parts/0/row");
    let first_name: &str = format!("memory-profiler-name-types-{}", first.as_str().unwrap_or_default()).leak();

    for (case, width, are_rings_beside, is_list_beside) in [("wide", 1_400.0, true, true), ("narrow", 900.0, false, true), ("very narrow", 480.0, false, false)]
    {
        // Act
        resize(&mut window, width, 900.0);

        // Assert
        let mut place = |name| window.debug_bounds(name).unwrap_or_default();
        let (types, retained) = (place("memory-profiler-largest-types"), place("memory-profiler-largest-retained"));
        assert_eq!(retained.left() >= types.right(), are_rings_beside, "{case}: {types:?} {retained:?}");
        assert_eq!(retained.top() >= types.bottom(), !are_rings_beside, "{case}: {types:?} {retained:?}");
        let (middle, name) = (place("memory-profiler-size-types"), place(first_name));
        assert_eq!(name.top() < middle.bottom(), is_list_beside, "{case}: {middle:?} {name:?}");
        check_list(&shell, &mut window, ("types", "largestTypes"), case);
        check_list(&shell, &mut window, ("retained", "largestRetained"), case);
    }
}

/// Covers MEMPROF-009: the overview has a scroll bar only when it is too low for its parts, and scrolls up to its very end.
#[test]
fn simulate_event_when_the_overview_is_too_low_should_scroll_to_its_end() {
    // Arrange
    let shell = with_overview_of(&heap_of_many_types());
    let mut window = open_window(&shell);
    resize(&mut window, 1_400.0, 1_200.0);
    let bar_with_room = window.debug_bounds("memory-profiler-overview-scroll-bar");
    resize(&mut window, 1_400.0, 300.0);
    let bar = window.debug_bounds("memory-profiler-overview-scroll-bar");
    let mut place = |name| window.debug_bounds(name).unwrap_or_default();
    let (page, before) = (place("memory-profiler-overview"), place("memory-profiler-heap"));

    // Act
    turn_wheel(&mut window, "memory-profiler-overview", -10_000.0);

    // Assert
    let after = window.debug_bounds("memory-profiler-heap").unwrap_or_default();
    assert!(bar_with_room.is_none(), "{bar_with_room:?}");
    assert!(bar.is_some_and(|shown| shown.right() == page.right() && shown.size.height == page.size.height), "{bar:?} in {page:?}");
    assert!(before.bottom() > page.bottom() && after.bottom() <= page.bottom(), "{before:?} {after:?} in {page:?}");
    assert_eq!(after.size.height, before.size.height, "nothing is squeezed");
}
