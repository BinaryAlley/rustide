//! Integration tests for the keyboard in the document: the drawing of What Holds It, the tiles of the snapshots, and the way from one part to the next.

use gpui::{MouseButton, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, StateRegistry};
use serde_json::{Value, json};

use crate::{
    held_objects::{CHAIN_END, chain_heap, open_object, with_held_array, with_objects_of},
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, open_window},
};

/// Presses `keys` one after the other, each after what the one before has started has ended.
fn press(window: &mut VisualTestContext, keys: &str) {
    for key in keys.split(' ') {
        window.simulate_keystrokes(key);
        draw(window);
    }
}

/// Presses each of `keys` and returns the name of the row or box that is selected after it.
fn selected_after<const COUNT: usize>(shell: &ProfilerShell, window: &mut VisualTestContext, keys: [&str; COUNT]) -> [String; COUNT] {
    keys.map(|key| {
        press(window, key);
        shell.rows(0, 1).get("selectedRow").and_then(Value::as_str).unwrap_or_default().to_owned()
    })
}

/// Returns the places of the tiles for which `field` holds.
fn tiles_with(shell: &ProfilerShell, field: &str) -> Vec<usize> {
    let snapshots = shell.state("/snapshots").as_array().cloned().unwrap_or_default();
    snapshots.iter().enumerate().filter(|(_, snapshot)| snapshot.get(field) == Some(&json!(true))).map(|(place, _)| place).collect()
}

/// Returns the shell with `count` snapshots, the first of which is open.
fn with_snapshots(count: usize) -> ProfilerShell {
    let shell = profiling(&grown_heap());
    for _ in 0..count {
        shell.run("memory-profiler.take-snapshot", &[]);
        shell.settle();
    }
    shell.open_snapshot(0);
    shell
}

/// Covers MEMPROF-069: up and down go from row to row, also between the shared stretch and the ways, left and right from way to way. A root and the end of
/// the drawing stop them.
#[test]
fn simulate_keystrokes_when_arrows_are_pressed_in_the_drawing_should_go_from_box_to_box() {
    // Arrange
    let shell = with_held_array();
    let mut window = open_window(&shell);
    click(&mut window, "holding-shared-0", MouseButton::Left, 1);

    // Act
    let selected = selected_after(&shell, &mut window, ["up", "left", "down", "down", "right", "down", "down", "left", "up", "left", "up"]);

    // Assert
    let expected = ["shared-0", "shared-0", "way-1-0", "way-1-0", "way-2-0", "way-2-1", "way-2-1", "way-2-1", "way-2-0", "way-1-0", "shared-0"];
    assert_eq!(selected, expected);
}

/// Covers MEMPROF-069 with MEMPROF-055: Enter opens the object of the selected box as a double-click does. The drawing has the keyboard as soon as it takes
/// the place of the table from which its object was opened.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_should_open_the_object_and_keep_the_keyboard() {
    // Arrange
    let shell = with_objects_of(&grown_heap(), "type-2");
    let mut window = open_window(&shell);
    shell.run("memory-profiler.filter", &[("text", "0x3000")]);
    shell.settle();
    draw(&mut window);
    click(&mut window, "memory-profiler-rows-row-0-name-text", MouseButton::Left, 1);

    // Act
    press(&mut window, "enter");
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");
    draw(&mut window);
    let opened = shell.state("/subject/address");
    let selected = selected_after(&shell, &mut window, ["down", "right"]);
    press(&mut window, "enter");
    shell.wait_until(|waiting| waiting.state("/holding/state") == "found");

    // Assert
    assert_eq!((opened, selected), (json!("0x3000"), ["way-1-0", "way-2-0"].map(str::to_owned)));
    assert_eq!((shell.state("/view"), shell.state("/subject/address")), (json!("what-holds-it"), json!("0x2020")));
}

/// Covers MEMPROF-069 and the edge case of a path through thousands of objects: the row between the boxes is selected like one of them and comes into view,
/// and Enter shows more there. The first of what it shows is selected then.
#[test]
fn simulate_keystrokes_when_the_row_between_the_boxes_is_reached_should_show_more_with_enter() {
    // Arrange
    let shell = with_objects_of(&chain_heap(), "type-3");
    open_object(&shell, CHAIN_END);
    let mut window = open_window(&shell);
    click(&mut window, "holding-shared-0", MouseButton::Left, 1);
    let was_drawn = window.debug_bounds("holding-shared-left-out").is_some();

    // Act
    press(&mut window, &["down"; 20].join(" "));
    let reached = (shell.rows(0, 1).get("selectedRow").cloned(), shell.state("/holding/selected"));
    let row = window.debug_bounds("holding-shared-left-out");
    press(&mut window, "enter");
    let opened = (shell.rows(0, 1).get("selectedRow").cloned(), shell.state("/holding/shared/leftOut"));
    let after = selected_after(&shell, &mut window, ["down", "up", "up"]);

    // Assert
    assert_eq!(reached.0, Some(json!("shared-left-out")));
    assert!(reached.1.as_str().is_some_and(|text| text.contains("2,460")), "{reached:?}");
    let height = window.update(|shown, _| shown.viewport_size().height);
    assert!(!was_drawn && row.is_some_and(|bounds| bounds.bottom() < height), "{row:?} in {height:?}");
    assert_eq!(opened, (Some(json!("shared-20")), json!(1_460)));
    assert_eq!(after, ["shared-21", "shared-20", "shared-19"]);
}

/// Covers MEMPROF-069 and MEMPROF-140: the row between the boxes can be selected by its name, and only where there is one.
#[test]
fn run_when_the_row_between_the_boxes_is_selected_should_open_no_object() {
    // Arrange
    let shell = with_objects_of(&chain_heap(), "type-3");
    open_object(&shell, CHAIN_END);

    // Act
    let selected = shell.run("memory-profiler.select-row", &[("row", "shared-left-out")]);
    let refused = [
        shell.run("memory-profiler.select-row", &[("row", "way-1-left-out")]),
        shell.run("memory-profiler.select-row", &[("row", "way-7-left-out")]),
        shell.run("memory-profiler.open-object", &[]),
    ];

    // Assert
    assert_eq!((selected, shell.rows(0, 1).get("selectedRow")), (CommandOutcome::Completed, Some(&json!("shared-left-out"))));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
}

/// Covers MEMPROF-049 and MEMPROF-069: Tab goes from the table to the filter box and back, and the tiles get the keyboard with the page of the session. The
/// arrow keys, Home and End go through the tiles.
#[test]
fn simulate_keystrokes_when_the_page_is_shown_should_give_the_tiles_the_keyboard() {
    // Arrange
    let shell = with_snapshots(3);
    let mut window = open_window(&shell);
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Left, 1);
    let at_first = tiles_with(&shell, "isSelected");

    // Act
    press(&mut window, "tab");
    window.simulate_input("Order");
    draw(&mut window);
    let filter = shell.state("/table/filter");
    press(&mut window, "tab");
    let row = selected_after(&shell, &mut window, ["home"]);
    shell.run("memory-profiler.show-session", &[]);
    draw(&mut window);
    let selected = ["tab", "down", "end", "right", "left", "home", "up"].map(|key| {
        press(&mut window, key);
        tiles_with(&shell, "isSelected")
    });
    press(&mut window, "shift-tab end");

    // Assert
    assert_eq!(at_first, Vec::<usize>::new());
    assert_eq!(selected, [vec![0], vec![1], vec![2], vec![2], vec![1], vec![0], vec![0]]);
    assert_eq!(filter, "Order");
    assert!(!row.concat().is_empty(), "the table has the keyboard");
    assert_eq!(tiles_with(&shell, "isSelected"), [2]);
}

/// Covers MEMPROF-049: Enter opens the selected snapshot, Space checks its box, and Delete deletes it after its question. The tile after it is selected then,
/// or the last one.
#[test]
fn simulate_keystrokes_when_a_tile_is_selected_should_do_what_the_mouse_can() {
    // Arrange
    let shell = with_snapshots(3);
    shell.run("memory-profiler.show-session", &[]);
    let mut window = open_window(&shell);
    let ids = [0, 1, 2].map(|place| shell.snapshot_id(place));
    click(&mut window, "memory-snapshot-2", MouseButton::Left, 1);
    let clicked = tiles_with(&shell, "isSelected");
    let question = || shell.context.read(|app| StateRegistry::read(app, "shell.question")).and_then(|state| state.get("id").cloned()).unwrap_or_default();
    let delete = |shown: &mut VisualTestContext| {
        press(shown, "delete");
        let asked = question();
        shell.run("window.answer-question", &[("question", &asked.to_string()), ("answer", "delete")]);
        draw(shown);
        asked.is_u64()
    };

    // Act
    press(&mut window, "space enter");
    shell.settle();
    let opened = (tiles_with(&shell, "isChosen"), shell.state("/subject/snapshot").to_string());
    shell.run("memory-profiler.show-session", &[]);
    draw(&mut window);
    let was_asked = delete(&mut window);
    let next = shell.snapshot_id(1);
    let after_the_middle = tiles_with(&shell, "isSelected");
    delete(&mut window);
    let after_the_last = tiles_with(&shell, "isSelected");

    // Assert
    assert_eq!((clicked, opened), (vec![1], (vec![1], ids[1].clone())));
    assert_eq!((was_asked, next, after_the_middle, after_the_last), (true, ids[2].clone(), vec![1], vec![0]));
}

/// Covers MEMPROF-049 and MEMPROF-069: Shift+F10 and the menu key open the menu of the selected tile and of the selected row, and so does the right mouse
/// button at a tile.
#[test]
fn simulate_keystrokes_when_the_menu_is_asked_for_should_open_that_of_what_is_selected() {
    // Arrange
    let shell = with_snapshots(2);
    let mut window = open_window(&shell);
    let is_open = |shown: &mut VisualTestContext| shown.debug_bounds("menu-0").is_some();
    click(&mut window, "memory-profiler-rows-row-1-name-text", MouseButton::Left, 1);

    // Act
    press(&mut window, "shift-f10");
    let of_the_row = is_open(&mut window);
    press(&mut window, "escape");
    let closed = is_open(&mut window);
    shell.run("memory-profiler.show-session", &[]);
    draw(&mut window);
    press(&mut window, "tab menu");
    let of_the_tile = is_open(&mut window);
    press(&mut window, "escape");
    click(&mut window, "memory-snapshot-2", MouseButton::Right, 1);
    let by_the_mouse = (is_open(&mut window), tiles_with(&shell, "isSelected"));
    click(&mut window, "menu-0-row-0", MouseButton::Left, 1);
    shell.settle();

    // Assert
    assert_eq!((of_the_row, closed, of_the_tile, by_the_mouse), (true, false, true, (true, vec![1])));
    assert_eq!(shell.state("/subject/snapshot").to_string(), shell.snapshot_id(1), "the first row opens the snapshot");
}

/// Covers MEMPROF-031 and MEMPROF-049: the keys that are typed into the box with a new name do nothing to the tile.
#[test]
fn simulate_keystrokes_when_a_name_is_typed_should_leave_the_tile_alone() {
    // Arrange
    let shell = with_snapshots(1);
    shell.run("memory-profiler.show-session", &[]);
    let mut window = open_window(&shell);
    click(&mut window, "memory-profiler.begin-rename-1", MouseButton::Left, 1);

    // Act
    window.simulate_input("At rest");
    press(&mut window, "space delete enter");

    // Assert
    assert_eq!(shell.state("/snapshots/0/name"), "At rest");
    assert_eq!((tiles_with(&shell, "isChosen"), shell.state("/snapshots").as_array().map(Vec::len)), (Vec::new(), Some(1)));
}

/// Covers MEMPROF-049, MEMPROF-140 and MEMPROF-147: a tile is selected by a command, which refuses a snapshot that is not there, and an agent that may not read
/// what programs hold.
#[test]
fn run_when_a_snapshot_is_selected_should_select_its_tile_for_those_who_may() {
    // Arrange
    let shell = with_snapshots(2);
    let second = shell.snapshot_id(1);

    // Act
    let refused = [
        shell.run("memory-profiler.select-snapshot", &[]),
        shell.run("memory-profiler.select-snapshot", &[("snapshot", "424242")]),
        shell.run_as_an_agent(&shell.all_but(&[READ_PROGRAM_OUTPUT.name]), "memory-profiler.select-snapshot", &[("snapshot", &second)]),
    ];
    let before = tiles_with(&shell, "isSelected");
    let selected = shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "memory-profiler.select-snapshot", &[("snapshot", &second)]);

    // Assert
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!((before, selected, tiles_with(&shell, "isSelected")), (Vec::new(), CommandOutcome::Completed, vec![1]));
}
