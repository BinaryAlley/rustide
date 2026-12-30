//! Integration tests for the document as it is drawn: what the mouse and the keys do in it.

use std::io::ErrorKind;

use gpui::{
    Bounds, Context, Entity, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, ScrollDelta,
    ScrollEvent, Styled as _, VisualTestContext, Window, div, point, px, size,
};
use rustide_commands::CommandOutcome;
use rustide_process_diagnostics::fixtures::{FakeHeapRuntime, FakeHeapStep};
use rustide_theme::Theme;
use rustide_user_interface::{DocumentWell, StateRegistry};
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};

use crate::profiler_shell::{ProfilerShell, grown_heap, profiling, two_programs};

/// A window that shows the document in front.
struct DocumentRoom {
    /// The documents.
    documents: Entity<DocumentWell>,
    /// Whether the document is in another window now.
    is_empty: bool,
}

impl Render for DocumentRoom {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().children(self.documents.read(context).active().filter(|_| !self.is_empty).map(|entry| entry.view().clone()))
    }
}

/// Opens a window with the document in front of `shell`.
pub(crate) fn open_window(shell: &ProfilerShell) -> VisualTestContext {
    let documents = shell.documents.clone();
    let mut context = shell.context.clone();
    let (_, opened) = context.add_window_view(move |_, room_context| {
        room_context.observe(&documents, |_, _, observer_context| observer_context.notify()).detach();
        DocumentRoom { documents, is_empty: false }
    });
    opened.simulate_resize(size(px(1_400.0), px(900.0)));
    let mut window = opened.clone();
    window.update(|activated, _| activated.activate_window());
    draw(&mut window);
    window
}

/// Takes the document out of `window`, or brings it back into it, as floating and docking do.
fn show_document(window: &mut VisualTestContext, is_shown: bool) {
    window.update(|shown, app| {
        if is_shown {
            shown.activate_window();
        }
        if let Some(Some(room)) = shown.root::<DocumentRoom>() {
            room.update(app, |changed, context| {
                changed.is_empty = !is_shown;
                context.notify();
            });
        }
    });
    draw(window);
}

/// Draws the window again, after everything that was started has ended.
pub(crate) fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|drawn, app| drawn.draw(app).clear(app));
    window.run_until_parked();
}

/// Makes the window `width` wide and `height` high. A scroll bar comes or goes only with the second drawing.
pub(crate) fn resize(window: &mut VisualTestContext, width: f32, height: f32) {
    window.simulate_resize(size(px(width), px(height)));
    draw(window);
    draw(window);
}

/// Returns where the things that tests call `names` are drawn, all of which have to be there.
pub(crate) fn places<const COUNT: usize>(window: &mut VisualTestContext, names: [&'static str; COUNT]) -> [Bounds<Pixels>; COUNT] {
    names.map(|name| {
        let bounds = window.debug_bounds(name);
        assert!(bounds.is_some(), "{name} is not drawn");
        bounds.unwrap_or_default()
    })
}

/// Returns the narrowest that a column with names may be (MEMPROF-154).
pub(crate) fn narrowest_names() -> Pixels {
    px(Theme::dark().metrics.memory_profiler_name_column_minimum_width.get())
}

/// Turns the wheel by `distance` pixels over the middle of what tests call `name`. A negative one shows what is further down.
pub(crate) fn turn_wheel(window: &mut VisualTestContext, name: &'static str, distance: f32) {
    let position = middle_of(window, name);
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(distance))), ..ScrollEvent::default() });
    draw(window);
}

/// Returns the middle of what tests call `name`, or the corner of the window when that is not drawn.
pub(crate) fn middle_of(window: &mut VisualTestContext, name: &'static str) -> Point<Pixels> {
    window.debug_bounds(name).map_or_default(|bounds| bounds.center())
}

/// Clicks `clicks` times on what tests call `name` with `button`.
pub(crate) fn click(window: &mut VisualTestContext, name: &'static str, button: MouseButton, clicks: usize) {
    let position = middle_of(window, name);
    window.simulate_mouse_move(position, None, Modifiers::none());
    for click_count in 1..=clicks {
        window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button, click_count });
    }
    draw(window);
}

/// Covers MEMPROF-003, MEMPROF-011 and MEMPROF-062: the list is filtered by typing, Esc empties the box, a click on a heading sorts, and a double-click
/// attaches.
#[test]
fn simulate_click_when_a_program_is_double_clicked_should_begin_a_session() {
    // Arrange
    let shell = ProfilerShell::new(two_programs()).expect("the shell starts");
    shell.open_with_programs(2);
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler.filter-button", MouseButton::Left, 1);
    window.simulate_input("sh");
    draw(&mut window);
    let filtered = shell.column("name");
    window.simulate_keystrokes("escape");
    draw(&mut window);
    let all = shell.column("name");
    click(&mut window, "memory-profiler-rows-heading-process", MouseButton::Left, 1);
    let sorted = shell.column("process");
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Right, 1);
    let menu = window.debug_bounds("menu-0");
    window.simulate_keystrokes("escape");
    draw(&mut window);
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Left, 2);

    // Assert
    assert_eq!((filtered, all), (vec![json!("Shop")], vec![json!("Bank"), json!("Shop")]));
    assert_eq!(sorted, [30, 31]);
    assert!(menu.is_some(), "the menu of the row opens");
    assert_eq!(shell.state("/session/name"), "Bank");
    assert!(window.debug_bounds("memory-profiler-program").is_some());
}

/// Covers MEMPROF-031 with DOCWELL-067: a name counts when the document goes to another window, when its box is left there, and when it is left back in the
/// first window.
#[test]
fn simulate_input_when_the_document_changes_its_window_should_rename_once_the_box_is_left() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let mut well = open_window(&shell);
    click(&mut well, "memory-profiler.take-snapshot-button", MouseButton::Left, 1);
    shell.settle();
    draw(&mut well);
    let type_name = |window: &mut VisualTestContext, name: &str| {
        click(window, "memory-profiler.begin-rename-1", MouseButton::Left, 1);
        window.simulate_input(name);
    };
    let leave = |window: &mut VisualTestContext| {
        window.update(Window::blur);
        draw(window);
        shell.state("/snapshots/0/name")
    };

    // Act
    type_name(&mut well, "At rest");
    show_document(&mut well, false);
    let mut floating = open_window(&shell);
    let moved = shell.state("/snapshots/0/name");
    type_name(&mut floating, "Floating");
    let named_there = leave(&mut floating);
    show_document(&mut floating, false);
    show_document(&mut well, true);
    type_name(&mut well, "Docked");
    let named_at_home = leave(&mut well);

    // Assert
    assert_eq!([moved, named_there, named_at_home], [json!("At rest"), json!("Floating"), json!("Docked")]);
}

/// Covers MEMPROF-020, MEMPROF-030 and MEMPROF-031: the buttons and links of a tile, and the name that is changed in it.
#[test]
fn simulate_click_when_a_tile_is_used_should_run_its_commands() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler.take-snapshot-button", MouseButton::Left, 1);
    shell.settle();
    draw(&mut window);
    click(&mut window, "memory-profiler.begin-rename-1", MouseButton::Left, 1);
    window.simulate_input("At rest");
    window.simulate_keystrokes("enter");
    draw(&mut window);
    let renamed = shell.state("/snapshots/0/name");
    click(&mut window, "memory-profiler.begin-rename-1", MouseButton::Left, 1);
    window.simulate_input("Other");
    window.simulate_keystrokes("escape");
    draw(&mut window);
    let kept = (shell.state("/snapshots/0/name"), shell.state("/snapshots/0/isRenaming"));
    click(&mut window, "memory-profiler.open-snapshot-1", MouseButton::Left, 1);
    shell.settle();
    draw(&mut window);

    // Assert
    assert_eq!((renamed, kept), (json!("At rest"), (json!("At rest"), json!(false))));
    assert_eq!(shell.state("/view"), "overview");
    assert!(window.debug_bounds("memory-profiler-overview").is_some(), "the first view of the snapshot is drawn");
    assert!(window.debug_bounds("memory-profiler.show-what-holds-it-tab").is_none(), "without an opened object there is nothing that holds it");
}

/// Covers MEMPROF-034, MEMPROF-035 and MEMPROF-036: a tile shows how far the work is with a way to cancel it, and a failure with another try.
#[test]
fn render_when_a_snapshot_is_worked_on_or_failed_should_show_what_can_be_done() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.computer.hold_memory_question(1);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.wait_until(|waiting| waiting.state("/snapshots/0/progress/stage") == "readingObjects");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler.cancel-snapshot-1", MouseButton::Left, 1);
    let left = shell.state("/snapshots");
    shell.computer.answer_memory_question();
    shell.wait_until(|waiting| waiting.state("/takeSnapshot/isEnabled") == true);
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::refusing(7));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    draw(&mut window);

    // Assert
    assert_eq!((left, shell.state("/snapshots/0/state")), (json!([]), json!("failed")));
    assert!(window.debug_bounds("memory-profiler.take-snapshot-").is_some(), "another try is offered");
}

/// Covers MEMPROF-040 to MEMPROF-042: two checked boxes give a row with Compare, and a number of objects in the comparison is a link.
#[test]
fn simulate_click_when_two_boxes_are_checked_should_compare_and_open_the_objects_of_a_number() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&grown_heap()));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    let mut window = open_window(&shell);
    let before = window.debug_bounds("memory-profiler-choice");

    // Act
    click(&mut window, "memory-snapshot-1-box", MouseButton::Left, 1);
    click(&mut window, "memory-snapshot-2-box", MouseButton::Left, 1);
    let choice = window.debug_bounds("memory-profiler-choice");
    click(&mut window, "memory-profiler.compare-button", MouseButton::Left, 1);
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(4)));
    draw(&mut window);
    click(&mut window, "memory-profiler-rows-row-1-objects-before-text", MouseButton::Left, 1);
    shell.settle();
    draw(&mut window);

    // Assert
    assert!(before.is_none() && choice.is_some(), "{before:?} {choice:?}");
    assert_eq!((shell.state("/view"), shell.state("/subject/snapshot")), (json!("objects"), shell.state("/snapshots/0/snapshot")));
    assert_eq!(shell.column("address"), ["0x3000"]);
}

/// Covers MEMPROF-052: Enter opens the objects of the selected type.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_on_a_type_should_open_its_objects() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    let mut window = open_window(&shell);
    click(&mut window, "memory-profiler-rows-row-2-name-text", MouseButton::Left, 1);
    let selected = shell.rows(0, 1).get("selectedRow").cloned();

    // Act
    window.simulate_keystrokes("enter");

    // Assert
    shell.settle();
    assert_eq!((selected, shell.state("/view"), shell.column("address")), (Some(json!("type-2")), json!("objects"), vec![json!("0x3000")]));
}

/// Covers MEMPROF-042: Enter on a row of the comparison opens the objects of the newer snapshot.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_in_a_comparison_should_open_the_objects_of_the_newer_snapshot() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.computer.add_program(30, "Shop", FakeHeapRuntime::telling(&grown_heap()));
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }
    shell.run("memory-profiler.compare", &[]);
    shell.wait_until(|waiting| waiting.rows(0, 1).get("rowCount") == Some(&json!(4)));
    let mut window = open_window(&shell);
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Left, 1);

    // Act
    window.simulate_keystrokes("enter");

    // Assert
    shell.settle();
    assert_eq!((shell.state("/view"), shell.state("/subject/snapshot")), (json!("objects"), shell.state("/snapshots/1/snapshot")));
    assert_eq!(shell.rows(0, 0).get("rowCount"), Some(&json!(2)));
}

/// Covers MEMPROF-003: the border between the snapshots and the view can be dragged.
#[test]
fn simulate_mouse_move_when_the_splitter_is_dragged_should_give_the_snapshots_more_room() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    let mut window = open_window(&shell);
    let share = || shell.state("/snapshotsShare").as_f64().unwrap_or_default();
    let (before, from) = (share(), middle_of(&mut window, "memory-profiler-splitter"));
    let to = point(from.x + px(200.0), from.y);

    // Act
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    draw(&mut window);
    window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    draw(&mut window);

    // Assert
    let after = middle_of(&mut window, "memory-profiler-splitter");
    assert!(share() > before && after.x > from.x, "{before} {after:?}");
}

/// Covers MEMPROF-100: closing the document asks before the snapshots go with it, and names their size.
#[test]
fn close_document_when_there_are_snapshots_should_ask_first() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Act
    let outcome = shell.run("window.close-document", &[]);
    let asked = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    shell.answer(&outcome, "close");
    let left = shell.context.read(|app| shell.documents.read(app).documents().len());

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    let loss = asked.pointer("/items/0/detail").and_then(Value::as_str).map(str::to_owned);
    assert_eq!((loss.as_deref(), left), (Some("1 snapshot, 195.4 KB of objects"), 0), "{asked}");
}

/// Covers MEMPROF-100: a document without a snapshot that could be opened closes at once.
#[test]
fn close_document_when_there_is_nothing_to_lose_should_ask_nothing() {
    // Arrange
    let shell = profiling(&FakeHeapStep::small_heap());

    // Act
    let outcome = shell.run("window.close-document", &[]);

    // Assert
    assert_eq!((outcome, shell.context.read(|app| shell.documents.read(app).documents().len())), (CommandOutcome::Completed, 0));
}

/// What Rustide could not do shows in the document too.
#[test]
fn render_when_the_programs_cannot_be_listed_should_show_why() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.fail_listing(ErrorKind::PermissionDenied);
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.run("debug.memory-profiler", &[]);
    shell.wait_until(|waiting| waiting.state("/programs/problem").is_string());

    // Act
    let mut window = open_window(&shell);

    // Assert
    let shown = ["memory-profiler-message", "memory-profiler-problem", "memory-profiler-note"].map(|name| window.debug_bounds(name).is_some());
    assert_eq!((shown, shell.state("/session")), ([true; 3], Value::Null));
}
