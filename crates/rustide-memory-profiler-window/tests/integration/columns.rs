//! Integration tests for the columns of the tables, which the user arranges (MEMPROF-007).

use gpui::{Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep};
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    held_objects::open_object,
    profiler_shell::{ProfilerShell, grown_heap, profiling, two_programs},
    profiler_window::{click, draw, open_window},
};

/// The kinds of tables, as the state and the commands call them, each with the word that the commands for its columns have.
const KINDS: [(&str, &str); 9] = [
    ("programs", "program"),
    ("types", "type"),
    ("objects", "object"),
    ("comparison", "comparison"),
    ("generations", "generation"),
    ("refers-to", "reference"),
    ("referred-to-by", "holder"),
    ("paths", "path"),
    ("merged-paths", "merged-path"),
];

/// Returns the shell with a table of `kind` in view.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test cannot go on without its shell")]
fn showing(kind: &str) -> ProfilerShell {
    if kind == "programs" {
        let shell = ProfilerShell::new(two_programs()).expect("the shell starts");
        shell.open_with_programs(2);
        return shell;
    }
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    let of_object = match kind {
        "refers-to" => Some("memory-profiler.show-refers-to"),
        "referred-to-by" => Some("memory-profiler.show-referred-to-by"),
        "paths" => Some("memory-profiler.show-paths"),
        "merged-paths" => Some("memory-profiler.show-merged-paths"),
        _ => None,
    };
    if kind == "generations" {
        shell.run("memory-profiler.show-generations", &[]);
        shell.settle();
    }
    if let Some(view) = of_object {
        // The delegate, which the list holds and which holds the array.
        shell.run("memory-profiler.open-type", &[("row", "type-1")]);
        shell.settle();
        open_object(&shell, "0x2020");
        shell.run(view, &[]);
        shell.settle();
    }
    if kind == "objects" {
        shell.run("memory-profiler.open-type", &[("row", "type-2")]);
        shell.settle();
    }
    if kind == "comparison" {
        shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&grown_heap()));
        shell.run("memory-profiler.take-snapshot", &[]);
        shell.settle();
        for place in 0..2 {
            shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
        }
        shell.run("memory-profiler.compare", &[]);
        shell.settle();
    }
    shell
}

/// Returns the ids of the columns of the table in view, left to right.
fn columns_of(shell: &ProfilerShell) -> Vec<String> {
    let columns = shell.state("/table/columns").as_array().cloned().unwrap_or_default();
    columns.iter().map(|column| column.get("column").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Returns how wide the heading that tests call `name` is, or 0 when it is not drawn.
fn width_of(window: &mut VisualTestContext, name: &'static str) -> f32 {
    window.debug_bounds(name).map_or_default(|bounds| bounds.size.width.into())
}

/// Returns the name of the command that does `action` with the columns of the tables of `kind`.
fn command(action: &str, kind: &str) -> &'static str {
    match (action, kind) {
        ("move", "generation") => "memory-profiler.move-generation-column",
        ("toggle", "generation") => "memory-profiler.toggle-generation-column",
        ("size", "generation") => "memory-profiler.set-generation-column-width",
        ("move", "reference") => "memory-profiler.move-reference-column",
        ("toggle", "reference") => "memory-profiler.toggle-reference-column",
        ("size", "reference") => "memory-profiler.set-reference-column-width",
        ("move", "holder") => "memory-profiler.move-holder-column",
        ("toggle", "holder") => "memory-profiler.toggle-holder-column",
        ("size", "holder") => "memory-profiler.set-holder-column-width",
        ("move", "merged-path") => "memory-profiler.move-merged-path-column",
        ("toggle", "merged-path") => "memory-profiler.toggle-merged-path-column",
        ("size", "merged-path") => "memory-profiler.set-merged-path-column-width",
        ("move", "path") => "memory-profiler.move-path-column",
        ("toggle", "path") => "memory-profiler.toggle-path-column",
        ("size", "path") => "memory-profiler.set-path-column-width",
        ("move", "program") => "memory-profiler.move-program-column",
        ("move", "type") => "memory-profiler.move-type-column",
        ("move", "object") => "memory-profiler.move-object-column",
        ("move", _) => "memory-profiler.move-comparison-column",
        ("toggle", "program") => "memory-profiler.toggle-program-column",
        ("toggle", "type") => "memory-profiler.toggle-type-column",
        ("toggle", "object") => "memory-profiler.toggle-object-column",
        ("toggle", _) => "memory-profiler.toggle-comparison-column",
        (_, "program") => "memory-profiler.set-program-column-width",
        (_, "type") => "memory-profiler.set-type-column-width",
        (_, "object") => "memory-profiler.set-object-column-width",
        (_, _) => "memory-profiler.set-comparison-column-width",
    }
}

/// Covers MEMPROF-007: in a narrow document the first column of each table can still be read, and the list is moved to the side for the others.
#[test]
fn render_when_the_document_is_narrow_should_keep_the_first_column_readable() {
    let readable = Theme::dark().metrics.memory_profiler_name_column_minimum_width.get();
    for (kind, _) in KINDS {
        // Arrange
        let shell = showing(kind);
        let mut window = open_window(&shell);

        // Act
        window.simulate_resize(size(px(640.0), px(600.0)));
        draw(&mut window);

        // Assert
        assert_eq!(shell.state("/table/kind"), kind);
        let width = width_of(&mut window, "memory-profiler-rows-heading-name");
        assert!(width >= readable, "{kind}: {width}");
    }
}

/// Covers MEMPROF-007, LISTCOL-011 and LISTCOL-012: the commands for each table move, size and hide its columns, the state tells it, and it holds for the
/// other documents and not for the other tables.
#[test]
fn column_commands_when_run_should_arrange_the_columns_of_their_table_alone() {
    for (kind, word) in KINDS {
        // Arrange
        let shell = showing(kind);
        let columns = || columns_of(&shell);
        let before = columns();
        let last = before.last().cloned().unwrap_or_default();
        let other = KINDS.iter().find(|(name, _)| *name != kind).map_or_default(|(_, other)| *other);

        // Act
        let foreign = [shell.run(command("move", other), &[("column", "name")]), shell.run(command("size", other), &[("column", "name"), ("width", "300")])];
        let untouched = (columns(), shell.state("/table/columnWidths/name"));
        let moved = shell.run(command("move", word), &[("column", &last), ("before", "name")]);
        let order = columns();
        let sized = shell.run(command("size", word), &[("column", &last), ("width", "333")]);
        let width = shell.state(&format!("/table/columnWidths/{last}"));
        let hidden = shell.run(command("toggle", word), &[("column", &last)]);
        let without = columns();
        let shown = shell.run(command("toggle", word), &[("column", &last)]);

        // Assert
        assert_eq!(foreign, [CommandOutcome::Completed, CommandOutcome::Completed], "{kind}");
        assert_eq!(untouched, (before.clone(), Value::Null), "{kind}");
        assert_eq!([moved, sized, hidden, shown], [const { CommandOutcome::Completed }; 4], "{kind}");
        assert_eq!((order.first(), order.len(), width), (Some(&last), before.len(), json!(333)), "{kind}");
        assert_eq!((without.contains(&last), without.len(), columns()), (false, before.len() - 1, order), "{kind}");
    }
}

/// Covers MEMPROF-007: the first column names the rows and stays, and what is no column of the table is refused.
#[test]
fn toggle_column_when_the_column_cannot_be_hidden_should_refuse_it() {
    // Arrange
    let shell = showing("types");
    let before = columns_of(&shell);

    // Act
    let refused = [("column", "name"), ("column", "process"), ("other", "bytes")].map(|pair| shell.run("memory-profiler.toggle-type-column", &[pair]));

    // Assert
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(columns_of(&shell), before);
}

/// Covers MEMPROF-007, LISTCOL-001, LISTCOL-002 and LISTCOL-010: what the mouse does with the headings is kept, also when another table was in view meanwhile.
#[test]
fn simulate_mouse_move_when_headings_are_dragged_should_keep_the_arrangement_of_the_table() {
    // Arrange
    let shell = showing("types");
    let mut window = open_window(&shell);
    let objects = window.debug_bounds("memory-profiler-rows-heading-objects").expect("the heading is drawn");
    let bytes = window.debug_bounds("memory-profiler-rows-heading-bytes").expect("the heading is drawn");
    let mut drag = |from: Point<Pixels>, to: Point<Pixels>| {
        window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        draw(&mut window);
        window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        draw(&mut window);
        window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        draw(&mut window);
    };

    // Act
    let line = point(objects.right() - px(1.0), objects.center().y);
    drag(line, point(line.x + px(60.0), line.y));
    let wider = shell.state("/table/columnWidths/objects").as_f64().unwrap_or_default();
    drag(bytes.center() + point(px(60.0), px(0.0)), point(objects.left() + px(5.0), objects.center().y));
    let order = columns_of(&shell);
    shell.run("memory-profiler.open-type", &[("row", "type-2")]);
    shell.settle();
    let of_objects = columns_of(&shell);
    shell.run("memory-profiler.show-types", &[]);
    shell.settle();

    // Assert
    assert!(wider > f64::from(f32::from(objects.size.width)), "{wider}");
    assert_eq!(order, ["name", "bytes", "objects", "retained-bytes"]);
    assert_eq!(of_objects, ["name", "address", "bytes", "retained-bytes"]);
    assert_eq!((columns_of(&shell), shell.state("/table/columnWidths/objects").as_f64()), (order, Some(wider)));
}

/// Covers MEMPROF-007: a right click on a heading opens the menu with which columns are shown and hidden.
#[test]
fn simulate_click_when_a_heading_is_right_clicked_should_offer_the_columns() {
    // Arrange
    let shell = showing("types");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler-rows-heading-bytes", MouseButton::Right, 1);
    let menu = window.debug_bounds("menu-0");
    // Below the four groupings and a line.
    click(&mut window, "menu-0-row-5", MouseButton::Left, 1);
    click(&mut window, "menu-1-row-0", MouseButton::Left, 1);

    // Assert
    assert!(menu.is_some(), "the menu opens");
    assert_eq!(columns_of(&shell), ["name", "bytes", "retained-bytes"], "the first row is that of Objects");
    assert!(window.debug_bounds("memory-profiler-rows-heading-objects").is_none(), "the column is gone");
}
