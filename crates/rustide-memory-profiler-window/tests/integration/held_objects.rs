//! Integration tests for What Holds It, the view of one object: what the state tells of it, and what the mouse does in the drawing.

use gpui::{Bounds, MouseButton, Pixels, ScrollDelta, ScrollEvent, VisualTestContext, point, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_process_diagnostics::{ObjectAddress, RuntimeTypeId, ToldObject, ToldRoot, ToldRootKind, ToldStaticField, fixtures::FakeHeapStep};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, middle_of, open_window},
};

/// How many objects the chain of [`chain_heap`] has.
const CHAIN_LENGTH: u32 = 2_500;

/// The address of the last object of the chain, which all others hold.
pub(crate) const CHAIN_END: &str = "0x12000";

/// The number of the type of the objects in the chain, as the runtime of the fixture tells it.
const CHAIN_TYPE: u64 = 0x13;

/// Returns the small heap with a chain of [`CHAIN_LENGTH`] objects more, each held by the one before it alone and the first by a local variable. The one at
/// [`CHAIN_END`] is the last.
pub(crate) fn chain_heap() -> Vec<FakeHeapStep> {
    // The chain runs from the highest address down, so that the end has the lowest.
    let address = |place: u32| ObjectAddress::new(0x12_000 + u64::from(CHAIN_LENGTH - 1 - place) * 0x20);
    let objects: Vec<ToldObject> = (0..CHAIN_LENGTH)
        .map(|place| ToldObject {
            address: address(place),
            size: 32,
            type_id: RuntimeTypeId::new(CHAIN_TYPE),
            reference_count: u64::from(place + 1 < CHAIN_LENGTH),
        })
        .collect();
    let references: Vec<ObjectAddress> = (1..CHAIN_LENGTH).map(address).collect();
    let root = ToldRoot {
        object: address(0),
        kind: ToldRootKind::LocalVariable,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    };
    let mut steps = vec![FakeHeapStep::Roots(1, vec![root])];
    // A block of the runtime has room for about 2,000 of them.
    steps.extend(objects.chunks(1_000).zip(2..).map(|(block, index)| FakeHeapStep::Objects(index, block.to_vec())));
    steps.extend(references.chunks(1_000).zip(2..).map(|(block, index)| FakeHeapStep::References(index, block.to_vec())));
    FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end)
}

/// Returns the shell with an open snapshot of a program whose runtime tells `steps`, in which the objects of the type in `row` are shown.
pub(crate) fn with_objects_of(steps: &[FakeHeapStep], row: &str) -> ProfilerShell {
    let shell = profiling(steps);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.open-type", &[("row", row)]);
    shell.settle();
    shell
}

/// Returns the name of the row with the object at `address` in the table in view.
fn row_of(shell: &ProfilerShell, address: &str) -> String {
    shell.run("memory-profiler.filter", &[("text", address)]);
    shell.settle();
    shell.column("row").first().and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Opens the object at `address` of the table in view and waits until it is known what holds it.
pub(crate) fn open_object(shell: &ProfilerShell, address: &str) -> CommandOutcome {
    let outcome = shell.run("memory-profiler.open-object", &[("row", &row_of(shell, address))]);
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    outcome
}

/// Returns the shell with What Holds It for the array of the small heap, which two ways lead to.
pub(crate) fn with_held_array() -> ProfilerShell {
    let shell = with_objects_of(&grown_heap(), "type-2");
    open_object(&shell, "0x3000");
    shell
}

/// Covers MEMPROF-055 to MEMPROF-058, MEMPROF-140, MEMPROF-141 and MEMPROF-143: the array is held by the list and by the delegate, which the list holds too.
#[test]
fn run_when_an_object_is_opened_should_tell_the_ways_to_its_roots() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    let outcome = open_object(&shell, "0x3000");

    // Assert
    assert_eq!((outcome, shell.state("/view")), (CommandOutcome::Completed, json!("what-holds-it")));
    let subject = json!({ "snapshot": shell.state("/snapshots/0/snapshot"), "type": "Shop.Order[]", "address": "0x3000" });
    assert_eq!(shell.state("/subject"), subject);
    let ways = json!([{ "stretch": "way-1", "objects": 1, "leftOut": 0 }, { "stretch": "way-2", "objects": 2, "leftOut": 0 }]);
    assert_eq!((shell.state("/holding/ways"), shell.state("/holding/hasMoreWays")), (ways, json!(false)));
    assert_eq!(shell.state("/holding/shared"), json!({ "stretch": "shared", "objects": 1, "leftOut": 0 }));
    assert_eq!(shell.column("row"), ["shared-0", "way-1-0", "way-1-root", "way-2-0", "way-2-1", "way-2-root"]);
    let addresses = [json!("0x3000"), json!("0x2000"), Value::Null, json!("0x2020"), json!("0x2000"), Value::Null];
    assert_eq!(shell.column("address"), addresses);
    let rows = shell.rows(0, 10);
    let list = json!({
        "row": "way-1-0", "name": "List<Größe>", "namespace": "System.Collections.Generic", "full-name": "System.Collections.Generic.List<Shop.Größe>",
        "address": "0x2000", "bytes": 32, "retained-bytes": 200_056, "field": null
    });
    assert_eq!((rows.pointer("/rows/1"), rows.get("rowCount")), (Some(&list), Some(&json!(6))));
    // The fixture has ten roots that hold the list: three local variables, two static fields, three handles, the finalizer and one of another kind.
    let root = json!({ "row": "way-1-root", "root": "local-variable", "name": "Local variable", "field": null, "toldType": null, "otherRoots": 9 });
    assert_eq!(rows.pointer("/rows/2"), Some(&root));
    assert!(shell.state("/line").as_str().is_some_and(|line| line.contains("0x3000") && line.contains("Snapshot 1")), "{}", shell.state("/line"));
}

/// Covers MEMPROF-008 and MEMPROF-141: agents read exact numbers of bytes where a person reads rounded ones.
#[test]
fn state_when_a_person_reads_rounded_sizes_should_have_the_exact_ones() {
    // Arrange
    let shell = with_held_array();

    // Act
    shell.run("memory-profiler.select-row", &[("row", "shared-0")]);

    // Assert
    let sizes = [0, 1, 2].map(|place| shell.state(&format!("/trail/{place}/size")));
    assert_eq!(sizes, ["4 objects, 201,056 bytes", "2 objects, 201,000 bytes", "200,000 bytes retained"]);
    assert_eq!(shell.state("/holding/selected"), "Shop.Order[] at 0x3000, 200,000 bytes, 200,000 bytes retained");
}

/// Covers MEMPROF-058: what is in memory although no root holds it says so instead of a drawing.
#[test]
fn run_when_nothing_holds_the_object_should_say_so() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    open_object(&shell, "0x50000");

    // Assert
    assert!(shell.state("/holding/message").as_str().is_some_and(|text| text.contains("root")), "{}", shell.state("/holding"));
    assert_eq!((shell.state("/holding/ways"), shell.column("address")), (json!([]), vec![json!("0x50000")]));
}

/// Covers MEMPROF-056 and MEMPROF-058: an object that a root holds itself has a way without other objects, and a static field is told by its name.
#[test]
fn run_when_a_static_field_holds_the_object_should_name_the_field() {
    // Arrange
    let (cached, type_id) = (ObjectAddress::new(0x50_000), RuntimeTypeId::new(0x12));
    let object = ToldObject { address: cached, size: 1_000, type_id, reference_count: 0 };
    let field = ToldStaticField { object: cached, type_id, name: "s_cache".to_owned(), is_of_thread: false };
    let steps = [FakeHeapStep::Objects(2, vec![object]), FakeHeapStep::StaticFields(vec![field])];
    let shell = with_objects_of(&FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end), "type-2");

    // Act
    open_object(&shell, "0x50000");

    // Assert
    assert_eq!(shell.column("row"), ["shared-0", "way-1-root"]);
    let root = json!({ "row": "way-1-root", "root": "static-field", "name": "Static field", "field": "s_cache", "toldType": "Shop.Order[]", "otherRoots": 0 });
    assert_eq!(shell.rows(1, 1).pointer("/rows/0"), Some(&root));
}

/// Covers MEMPROF-034 and MEMPROF-056: before the retained sizes are known a text says so, and the paths follow by themselves.
#[test]
fn run_when_the_retained_sizes_are_not_known_should_find_the_paths_once_they_are() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.hold_memory_question(3);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/canOpen") == true);
    shell.open_snapshot(0);
    shell.run("memory-profiler.open-type", &[("row", "type-2")]);
    shell.wait_until(|waiting| waiting.state("/table/isArranging") == false);

    // Act
    shell.run("memory-profiler.open-object", &[("row", &row_name(&shell))]);
    let early = (shell.state("/holding/state"), shell.state("/holding/message"));
    shell.computer.answer_memory_question();
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");

    // Assert
    assert!(early.0 == "waiting" && early.1.is_string(), "{early:?}");
    assert_eq!(shell.state("/holding/ways").as_array().map(Vec::len), Some(2));
}

/// Returns the name of the first row of the table in view.
fn row_name(shell: &ProfilerShell) -> String {
    shell.column("row").first().and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Covers MEMPROF-059 and MEMPROF-140: a box is selected by its name, and opens its object with or without a name.
#[test]
fn run_when_a_box_is_opened_should_show_what_holds_that_object() {
    // Arrange
    let shell = with_held_array();
    let at_first = shell.rows(0, 1).get("selectedRow").cloned();

    // Act
    let selected = shell.run("memory-profiler.select-row", &[("row", "way-2-0")]);
    let wrong = ["way-3-0", "way-2-9", "way-1-root", "object-1"].map(|row| shell.run("memory-profiler.select-row", &[("row", row)]));
    let kept = shell.rows(0, 1).get("selectedRow").cloned();
    shell.run("memory-profiler.open-object", &[]);
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");

    // Assert
    assert_eq!((at_first, selected, kept), (Some(json!("shared-0")), CommandOutcome::Completed, Some(json!("way-2-0"))));
    assert!(wrong.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{wrong:?}");
    assert_eq!(shell.state("/subject/address"), "0x2020");
    assert_eq!(shell.column("address"), [json!("0x2020"), json!("0x2000"), Value::Null]);
}

/// Covers MEMPROF-056: when another object is opened before it is known what holds the first one, the answer about the first never shows up.
#[test]
fn run_when_another_object_is_opened_during_the_search_should_show_only_what_holds_that_one() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let rows = ["0x3000", "0x50000"].map(|address| row_of(&shell, address));
    shell.run("memory-profiler.filter", &[("text", "")]);
    shell.settle();

    // Act
    let views = shell.context.update(|app| {
        rows.each_ref().map(|row| {
            CommandDispatcher::run(CommandId::new("memory-profiler.show-objects"), &CommandArguments::default(), app);
            CommandDispatcher::run(CommandId::new("memory-profiler.open-object"), &CommandArguments::default().with("row", row), app)
        })
    });
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    shell.settle();

    // Assert
    assert_eq!(views, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!((shell.state("/subject/address"), shell.state("/holding/ways")), (json!("0x50000"), json!([])));
}

/// Covers MEMPROF-055: without a selected object, and for a row of a type, there is nothing to open.
#[test]
fn run_when_no_object_is_selected_should_open_nothing() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    let without = shell.run("memory-profiler.open-object", &[]);
    let unknown = shell.run("memory-profiler.open-object", &[("row", "object-999")]);
    let view = shell.run("memory-profiler.show-what-holds-it", &[]);
    shell.run("memory-profiler.show-types", &[]);
    let of_a_type = shell.run("memory-profiler.open-object", &[("row", "type-2")]);

    // Assert
    for outcome in [without, unknown, view, of_a_type] {
        assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    }
    assert_eq!(shell.state("/view"), "types");
}

/// Covers MEMPROF-003 and MEMPROF-038: the view stays as it was left while another is shown, and goes with its snapshot.
#[test]
fn run_when_another_view_was_shown_should_keep_the_object_until_its_snapshot_is_deleted() {
    // Arrange
    let shell = with_held_array();
    shell.run("memory-profiler.show-types", &[]);

    // Act
    shell.run("memory-profiler.show-what-holds-it", &[]);
    let kept = (shell.state("/view"), shell.state("/subject/address"));
    shell.answer(&shell.run("memory-profiler.delete-snapshot", &[("snapshot", &shell.snapshot_id(0))]), "delete");

    // Assert
    assert_eq!(kept, (json!("what-holds-it"), json!("0x3000")));
    assert_eq!((shell.state("/view"), shell.state("/holding")), (Value::Null, Value::Null));
}

/// Covers the edge case of a path through thousands of objects, and MEMPROF-141: the state has all of them, in parts.
#[test]
fn run_when_a_path_is_long_should_leave_out_its_middle_until_it_is_opened() {
    // Arrange
    let shell = with_objects_of(&chain_heap(), "type-3");
    open_object(&shell, CHAIN_END);
    let left_out = || shell.state("/holding/shared/leftOut");
    let at_first = left_out();

    // Act
    let mut counts = Vec::new();
    for _ in 0..3 {
        shell.run("memory-profiler.show-left-out", &[("stretch", "shared")]);
        counts.push(left_out());
    }
    let wrong = ["shared", "way-1", "way-9", ""].map(|stretch| shell.run("memory-profiler.show-left-out", &[("stretch", stretch)]));

    // Assert
    assert_eq!((at_first, counts), (json!(2_460), vec![json!(1_460), json!(460), json!(0)]));
    assert!(wrong.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{wrong:?}");
    let last = shell.rows(2_499, 5);
    assert_eq!(
        (last.get("rowCount"), last.pointer("/rows/0/row"), last.pointer("/rows/1/row")),
        (Some(&json!(2_501)), Some(&json!("shared-2499")), Some(&json!("way-1-root")))
    );
}

/// Covers MEMPROF-055, MEMPROF-056 and MEMPROF-059: a double-click on an object draws what holds it, a click on a box shows its address and sizes, and a
/// double-click opens it.
#[test]
fn simulate_click_when_a_box_is_used_should_select_and_open_its_object() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler-rows-row-0-name-text", MouseButton::Left, 2);
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    draw(&mut window);
    let [array, list, root, action] = ["holding-shared-0", "holding-way-1-0", "holding-way-1-root", "holding-way-2-0"].map(|name| window.debug_bounds(name));
    let has_note = ["memory-profiler-ways", "memory-profiler-selected-box", "memory-profiler-field-note"].map(|name| window.debug_bounds(name).is_some());
    click(&mut window, "holding-way-2-0", MouseButton::Left, 1);
    let selected = shell.rows(0, 1).get("selectedRow").cloned();
    click(&mut window, "holding-way-2-0", MouseButton::Left, 2);

    // Assert
    assert_eq!((has_note, selected), ([true; 3], Some(json!("way-2-0"))));
    let is_above = |upper: Option<Bounds<Pixels>>, lower: Option<Bounds<Pixels>>| upper.zip(lower).is_some_and(|(one, other)| one.bottom() < other.top());
    assert!(is_above(array, list) && is_above(list, root), "{array:?} {list:?} {root:?}");
    assert!(list.zip(action).is_some_and(|(one, other)| one.right() < other.left()), "{list:?} {action:?}");
    assert_eq!(shell.state("/subject/address"), "0x2020");
}

/// Covers MEMPROF-059: a drawing that is wider than its room is scrolled sideways, which is what the wheel with Shift asks for on every system.
#[test]
fn simulate_event_when_the_wheel_turns_sideways_should_move_the_ways() {
    // Arrange
    let shell = with_held_array();
    let mut window = open_window(&shell);
    window.simulate_resize(size(px(500.0), px(900.0)));
    draw(&mut window);
    let position = middle_of(&mut window, "holding-shared-0");
    let left = |shown: &mut VisualTestContext| shown.debug_bounds("holding-way-1-0").map(|bounds| bounds.left());
    let before = left(&mut window);

    // Act
    let delta = ScrollDelta::Pixels(point(px(-40.0), px(0.0)));
    window.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    draw(&mut window);

    // Assert
    let after = left(&mut window);
    assert!(before.zip(after).is_some_and(|(old, new)| new < old), "{before:?} {after:?}");
}

/// Covers MEMPROF-059 and the edge case of a path through thousands of objects: the wheel scrolls the drawing, only the boxes in sight are drawn, and the row
/// between them opens more.
#[test]
fn simulate_click_when_the_row_between_the_boxes_is_clicked_should_show_more_of_them() {
    // Arrange
    let shell = with_objects_of(&chain_heap(), "type-3");
    open_object(&shell, CHAIN_END);
    let mut window = open_window(&shell);
    let position = middle_of(&mut window, "holding-shared-5");
    let drawn_at_first = ["holding-shared-0", "holding-shared-left-out"].map(|name| window.debug_bounds(name).is_some());

    // Act
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-700.0)));
    window.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    draw(&mut window);
    let drawn_after_scrolling = ["holding-shared-0", "holding-shared-left-out"].map(|name| window.debug_bounds(name).is_some());
    click(&mut window, "holding-shared-left-out", MouseButton::Left, 1);

    // Assert
    assert_eq!((drawn_at_first, drawn_after_scrolling), ([true, false], [false, true]));
    assert_eq!(shell.state("/holding/shared/leftOut"), 1_460);
    assert!(window.debug_bounds("holding-shared-20").is_some() && window.debug_bounds("holding-shared-1000").is_none(), "only what is in sight is drawn");
}
