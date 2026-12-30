//! Integration tests for the view Similar Retention (MEMPROF-075, MEMPROF-076).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    held_objects::chain_heap,
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, narrowest_names, open_window, places, resize},
};

/// Returns the shell with the similar objects of a snapshot of a heap with two arrays, of which one is held.
fn with_similar_objects() -> ProfilerShell {
    let shell = profiling(&grown_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-similar-retention", &[]);
    shell.settle();
    shell
}

/// Covers MEMPROF-075, MEMPROF-076 and MEMPROF-141: two arrays of which only one is held are not in one group, and the paths of the selected one are told.
#[test]
fn run_when_a_group_is_selected_should_show_its_paths() {
    // Arrange
    let shell = with_similar_objects();
    let (sizes, before) = (shell.column("bytes"), shell.state("/examples"));

    // Act
    let outcome = shell.run("memory-profiler.select-row", &[("row", "similar-0")]);
    shell.settle();

    // Assert
    assert_eq!((outcome, sizes, before), (CommandOutcome::Completed, vec![json!(200_000), json!(1_000), json!(32), json!(24)], Value::Null));
    let paths = shell.state("/examples/paths");
    let addresses: Vec<_> = (0..2).map(|place| paths.pointer(&format!("/0/objects/rows/{place}/address")).cloned()).collect();
    assert_eq!(addresses, [Some(json!("0x3000")), Some(json!("0x2000"))], "{paths}");
    assert_eq!(paths.as_array().map(Vec::len), Some(1), "a group of one object has one path");
}

/// Covers MEMPROF-075: nothing holds the object of the group, so that there is no path but a text.
#[test]
fn run_when_nothing_holds_the_group_should_say_so() {
    // Arrange
    let shell = with_similar_objects();

    // Act
    shell.run("memory-profiler.select-row", &[("row", "similar-1")]);
    shell.settle();

    // Assert
    assert!(shell.state("/examples/paths/0/object/message").as_str().is_some_and(|text| !text.is_empty()));
}

/// Covers MEMPROF-075: a group opens as a set of objects, and a box of a path as an object.
#[test]
fn run_when_a_group_or_a_box_is_opened_should_open_it() {
    // Arrange
    let shell = with_similar_objects();
    shell.run("memory-profiler.select-row", &[("row", "similar-0")]);
    shell.settle();

    // Act
    let group = shell.run("memory-profiler.open-similar", &[("row", "similar-1")]);
    shell.settle();
    let opened = (shell.state("/view"), shell.column("address"));
    shell.run("memory-profiler.back", &[]);
    shell.settle();
    let object = shell.run("memory-profiler.open-object", &[("row", "first-shared-1")]);
    shell.settle();

    // Assert
    assert_eq!((group, opened), (CommandOutcome::Completed, (json!("objects"), vec![json!("0x50000")])));
    assert_eq!((object, shell.state("/subject/address")), (CommandOutcome::Completed, json!("0x2000")));
}

/// Covers MEMPROF-075 and MEMPROF-076: a chain of one type is one group, whose two paths are drawn beside the groups; a long one leaves boxes out.
#[test]
fn simulate_click_when_a_group_is_clicked_should_draw_two_paths() {
    // Arrange
    let shell = profiling(&chain_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-similar-retention", &[]);
    shell.settle();
    let mut window = open_window(&shell);
    let message = window.debug_bounds("memory-profiler-paths-message");

    // Act
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Left, 1);
    shell.settle();
    draw(&mut window);

    // Assert
    assert!(message.is_some(), "before a group is selected a text says what to do");
    assert_eq!(shell.column("objects").get(1), Some(&json!(2_500)));
    assert_eq!(shell.state("/examples/paths").as_array().map(Vec::len), Some(2));
    assert!(window.debug_bounds("memory-profiler-paths-message").is_none());
    let left_out = ["first-", "second-"].map(|prefix| {
        let count = |known: &ProfilerShell| known.state("/examples/paths").as_array().cloned().unwrap_or_default();
        let find = |paths: Vec<Value>| paths.into_iter().find(|path| path.get("prefix") == Some(&json!(prefix))).unwrap_or_default();
        find(count(&shell)).pointer("/object/shared/leftOut").and_then(Value::as_u64).unwrap_or_default()
    });
    assert!(left_out.iter().any(|count| *count > 0), "{left_out:?}");
}

/// Covers MEMPROF-059 in these drawings: more boxes of the stretch of one path are shown by its name.
#[test]
fn run_when_a_stretch_of_a_path_is_opened_should_leave_out_fewer() {
    // Arrange
    let shell = profiling(&chain_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell.run("memory-profiler.show-similar-retention", &[]);
    shell.settle();
    let largest = shell.column("row").get(1).cloned().unwrap_or_default();
    shell.run("memory-profiler.select-row", &[("row", largest.as_str().unwrap_or_default())]);
    shell.settle();
    let left_out = |place: usize| shell.state(&format!("/examples/paths/{place}/object/shared/leftOut")).as_u64().unwrap_or_default();
    let (place, stretch) = if left_out(0) > 0 { (0, "first-shared") } else { (1, "second-shared") };
    let before = left_out(place);

    // Act
    let outcome = shell.run("memory-profiler.show-left-out", &[("stretch", stretch)]);
    let unknown = shell.run("memory-profiler.show-left-out", &[("stretch", "third-shared")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(left_out(place) < before, "{before}");
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers MEMPROF-075 and MEMPROF-154: the paths stand beside the groups in a wide document and below them in a narrow one, with names that can be read.
#[test]
fn render_when_the_document_is_narrow_should_put_the_paths_below_the_groups() {
    // Arrange
    let shell = with_similar_objects();
    let mut window = open_window(&shell);

    for (width, is_narrow) in [(1_400.0, false), (640.0, true), (400.0, true)] {
        // Act
        resize(&mut window, width, 900.0);
        draw(&mut window);

        // Assert
        let [groups, paths, names] = places(&mut window, ["memory-profiler-rows-rows", "memory-profiler-paths-message", "memory-profiler-rows-heading-name"]);
        let (is_below, is_beside) = (paths.top() >= groups.bottom(), paths.left() >= groups.right());
        assert_eq!((is_below, is_beside), (is_narrow, !is_narrow), "{width}: {groups:?} {paths:?}");
        assert!(names.size.width.round() >= narrowest_names(), "{width}: {names:?}");
    }
}
