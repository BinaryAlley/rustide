//! Integration tests for the view Dominators (MEMPROF-070 to MEMPROF-074).

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::{ObjectAddress, RuntimeTypeId, ToldObject, ToldRoot, ToldRootKind, fixtures::FakeHeapStep};
use serde_json::{Value, json};

use crate::{
    held_objects::with_objects_of,
    overview::with_overview,
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{draw, narrowest_names, open_window, places, resize},
};

/// Returns the shell with the dominators of a snapshot of a program whose runtime tells `steps`.
fn with_dominators(steps: &[FakeHeapStep]) -> ProfilerShell {
    let shell = profiling(steps);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-dominators", &[]);
    shell.settle();
    shell
}

/// Returns the small heap with two objects of 100 bytes that roots hold, both of which refer to one of 900,000 bytes. All are of one type.
fn heap_held_together() -> Vec<FakeHeapStep> {
    let object = |address, size, reference_count| ToldObject { address: ObjectAddress::new(address), size, type_id: RuntimeTypeId::new(0x13), reference_count };
    let root = |address| ToldRoot {
        object: ObjectAddress::new(address),
        kind: ToldRootKind::LocalVariable,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    };
    let steps = [
        FakeHeapStep::Objects(2, vec![object(0x60_000, 100, 1), object(0x60_100, 100, 1), object(0x70_000, 900_000, 0)]),
        FakeHeapStep::References(2, vec![ObjectAddress::new(0x70_000); 2]),
        FakeHeapStep::Roots(1, vec![root(0x60_000), root(0x60_100)]),
    ];
    FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end)
}

/// Returns the names, the retained bytes and the levels of the rows in view.
fn facts(shell: &ProfilerShell) -> Vec<(Value, Value, Value)> {
    let sizes = shell.column("retained-bytes");
    shell.column("full-name").into_iter().zip(sizes).zip(shell.column("level")).map(|((name, bytes), level)| (name, bytes, level)).collect()
}

/// Clicks `clicks` times at `share` of the width of the chart and `depth` bars of 24 pixels below its top.
fn click_bar(window: &mut VisualTestContext, share: f32, depth: f32, clicks: usize) {
    let bounds = window.debug_bounds("memory-profiler-chart").unwrap_or_default();
    let position = point(bounds.left() + bounds.size.width * share, bounds.top() + px(depth * 24.0));
    window.simulate_mouse_move(position, None, Modifiers::none());
    for click_count in 1..=clicks {
        window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button: MouseButton::Left, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button: MouseButton::Left, click_count });
    }
    draw(window);
}

/// Covers MEMPROF-070, MEMPROF-071 and MEMPROF-141: the first row is the whole set, the list below it holds the rest, and the chart has the same.
#[test]
fn run_when_dominators_are_shown_should_list_what_holds_what() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    let closed = (shell.column("retained-bytes"), shell.column("retained-objects"), shell.column("isOpen"));

    // Act
    shell.run("memory-profiler.toggle-row", &[("row", "node-1")]);
    shell.settle();

    // Assert
    // What nothing holds is not in it.
    assert_eq!(closed, (vec![json!(200_056), json!(200_056)], vec![json!(3), json!(3)], vec![json!(true), json!(false)]));
    assert_eq!(shell.column("retained-bytes"), [200_056, 200_056, 200_000, 24]);
    assert_eq!(shell.column("level"), [0, 1, 2, 2]);
    assert_eq!((shell.state("/view"), shell.state("/chart/middleBytes")), (json!("dominators"), json!(200_056)));
    let parts = shell.state("/chart/parts");
    assert_eq!((parts.pointer("/0/level"), parts.pointer("/0/row")), (Some(&json!(1)), Some(&json!("node-1"))), "{parts}");
    assert_eq!(parts.pointer("/0/share").and_then(Value::as_f64), Some(1.0));
    assert_eq!(shell.state("/chart/isMostlyHeldTogether"), false);
}

/// Covers MEMPROF-070: objects of one type below the same one are one row, with how many they are.
#[test]
fn run_when_a_row_puts_objects_together_should_say_how_many_and_open_them() {
    // Arrange
    let shell = with_dominators(&heap_held_together());
    let names = shell.column("name");
    let place = names.iter().position(|name| name.as_str().is_some_and(|text| text.ends_with("\u{D7} 3")));
    let row = place.and_then(|found| shell.column("row").get(found).cloned()).unwrap_or_default();

    // Act
    let outcome = shell.run("memory-profiler.open-dominators", &[("row", row.as_str().unwrap_or_default())]);
    shell.settle();

    // Assert
    assert_eq!((outcome, shell.state("/view")), (CommandOutcome::Completed, json!("objects")), "{names:?}");
    assert_eq!(shell.column("address").len(), 3);
}

/// Covers MEMPROF-073: when most is held only by several together, the view says so.
#[test]
fn run_when_most_is_held_together_should_say_so() {
    // Act
    let shell = with_dominators(&heap_held_together());

    // Assert
    assert_eq!((shell.state("/chart/heldTogetherBytes"), shell.state("/chart/isMostlyHeldTogether")), (json!(900_000), json!(true)));
    let window = &mut open_window(&shell);
    assert!(window.debug_bounds("memory-profiler-held-together").is_some());
}

/// Covers MEMPROF-074: of a set only what leads to it is listed, and only its objects count.
#[test]
fn run_when_dominators_of_a_type_are_shown_should_count_only_its_objects() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");

    // Act
    shell.run("memory-profiler.show-dominators", &[]);
    shell.settle();
    shell.run("memory-profiler.toggle-row", &[("row", "node-1")]);
    shell.settle();

    // Assert
    assert_eq!((shell.column("retained-bytes"), shell.column("retained-objects")), (vec![json!(200_000); 3], vec![json!(1); 3]));
    assert_eq!(shell.column("full-name").last(), Some(&json!("Shop.Order[]")));
}

/// Covers MEMPROF-072: a row that is not shown yet is selected with all above it opened, and Only This Path leaves just these.
#[test]
fn run_when_a_part_of_the_chart_is_selected_should_open_the_tree_down_to_it() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    let part = shell.state("/chart/parts/1/row");

    // Act
    let outcome = shell.run("memory-profiler.select-row", &[("row", part.as_str().unwrap_or_default())]);
    shell.settle();
    let selected = shell.rows(0, 0).get("selectedRow").cloned();
    let all = shell.column("row");
    shell.run("memory-profiler.only-this-path", &[]);
    shell.settle();
    let path = (shell.column("retained-bytes"), shell.state("/chart/isOnlyThisPath"));
    shell.run("memory-profiler.only-this-path", &[]);
    shell.settle();

    // Assert
    assert_eq!((outcome, selected), (CommandOutcome::Completed, Some(part)));
    assert_eq!(path, (vec![json!(200_056), json!(200_056), json!(200_000)], json!(true)));
    assert_eq!((all.len(), shell.column("row")), (4, all));
}

/// Covers MEMPROF-072: the middle changes and goes back one level at a time, and what holds nothing cannot be it.
#[test]
fn run_when_a_row_is_made_the_middle_should_draw_what_is_below_it() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    let first = shell.run("memory-profiler.leave-middle", &[]);

    // Act
    shell.run("memory-profiler.set-middle", &[("row", "node-1")]);
    shell.settle();
    let middle = (shell.state("/chart/middle"), shell.state("/chart/parts/0/level"), shell.state("/chart/canLeaveMiddle"));
    let leaf = shell.state("/chart/parts/0/row");
    let refused = shell.run("memory-profiler.set-middle", &[("row", leaf.as_str().unwrap_or_default())]);
    let unknown = shell.run("memory-profiler.set-middle", &[("row", "node-999")]);
    shell.run("memory-profiler.leave-middle", &[]);
    shell.settle();

    // Assert
    assert!(!matches!(first, CommandOutcome::Completed), "{first:?}");
    assert_eq!(middle, (json!("node-1"), json!(1), json!(true)));
    assert!(matches!((&refused, &unknown), (CommandOutcome::Failed { .. }, CommandOutcome::Failed { .. })), "{refused:?} {unknown:?}");
    assert_eq!(shell.state("/chart/middle"), "node-0");
}

/// Covers MEMPROF-062 in this view: a row that matches is listed with those above it.
#[test]
fn run_when_the_tree_is_filtered_should_keep_what_is_above_a_match() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    shell.run("memory-profiler.toggle-row", &[("row", "node-1")]);
    shell.settle();

    // Act
    shell.run("memory-profiler.filter", &[("text", "Order")]);
    shell.settle();

    // Assert
    let rows = facts(&shell);
    assert_eq!(rows.last(), Some(&(json!("Shop.Order[]"), json!(200_000), json!(2))), "{rows:?}");
    assert_eq!(rows.iter().filter(|(_, bytes, _)| *bytes == json!(24)).count(), 0, "{rows:?}");
}

/// Covers MEMPROF-066: a part of the ring of the overview leads to its group.
#[test]
fn run_when_a_type_is_given_should_select_its_outermost_row() {
    // Arrange
    let shell = with_overview();

    // Act
    let outcome = shell.run("memory-profiler.show-dominators", &[("row", "type-0")]);
    shell.settle();
    let wrong = shell.run("memory-profiler.show-dominators", &[("row", "object-1")]);

    // Assert
    assert_eq!((outcome, shell.state("/view")), (CommandOutcome::Completed, json!("dominators")));
    assert_eq!(shell.rows(0, 0).get("selectedRow"), Some(&json!("node-1")));
    assert!(matches!(wrong, CommandOutcome::Failed { .. }), "{wrong:?}");
}

/// Covers MEMPROF-071 and MEMPROF-072: a click on a bar selects its row, a double-click makes it the middle, and a click on the middle goes back.
#[test]
fn simulate_click_when_a_bar_is_clicked_should_select_its_row() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    shell.run("memory-profiler.show-bars", &[]);
    let mut window = open_window(&shell);
    draw(&mut window);

    // Act
    click_bar(&mut window, 0.3, 2.5, 1);
    shell.settle();
    let selected = shell.rows(0, 0).get("selectedRow").cloned();
    click_bar(&mut window, 0.3, 1.5, 2);
    shell.settle();
    draw(&mut window);
    let middle = shell.state("/chart/middle");
    click_bar(&mut window, 0.3, 0.5, 1);
    shell.settle();

    // Assert
    assert_eq!((shell.state("/chart/form"), selected), (json!("bars"), Some(shell.state("/chart/parts/1/row"))));
    assert_eq!((middle, shell.state("/chart/middle")), (json!("node-1"), json!("node-0")));
    assert!(window.debug_bounds("memory-profiler-rows-row-1-name-mark").is_some(), "the row has the color of its part");
}

/// Covers MEMPROF-070: the border between the chart and the tree moves, and other views have none.
#[test]
fn run_when_the_splitter_is_moved_should_keep_the_share() {
    // Arrange
    let shell = with_dominators(&grown_heap());

    // Act
    let outcome = shell.run("memory-profiler.move-view-splitter", &[("share", "0.25")]);
    let share = shell.state("/viewShare");
    shell.run("memory-profiler.show-types", &[]);
    let refused = shell.run("memory-profiler.move-view-splitter", &[("share", "0.25")]);

    // Assert
    assert_eq!((outcome, share), (CommandOutcome::Completed, json!(0.25)));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
}

/// Covers MEMPROF-070 and MEMPROF-154: the tree stands beside the chart in a wide document and below it in a narrow one, with names that can be read.
#[test]
fn render_when_the_document_is_narrow_should_put_the_tree_below_the_chart() {
    // Arrange
    let shell = with_dominators(&grown_heap());
    let mut window = open_window(&shell);

    for (width, is_narrow) in [(1_400.0, false), (640.0, true), (400.0, true)] {
        // Act
        resize(&mut window, width, 900.0);
        draw(&mut window);

        // Assert
        let [chart, tree, names] = places(&mut window, ["memory-profiler-chart", "memory-profiler-rows-rows", "memory-profiler-rows-heading-name"]);
        let (is_below, is_beside) = (tree.top() >= chart.bottom(), tree.left() >= chart.right());
        assert_eq!((is_below, is_beside), (is_narrow, !is_narrow), "{width}: {chart:?} {tree:?}");
        assert!(names.size.width.round() >= narrowest_names(), "{width}: {names:?}");
    }
}
