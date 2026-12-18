//! Integration tests for the keys of the Solution Explorer's tree (specs/solution-explorer/tree.md, SETREE-033).

use gpui::{px, size};

use crate::search_shell::{Focus, SOLUTION_ROW, SearchShell, bounds_of, row_selector};

/// Covers SETREE-033: Down and Up select the row below or above, and stop at the last and the first.
#[test]
fn arrow_keys_when_the_tree_is_focused_should_select_the_next_row_up_to_the_ends() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let steps = [
        ("down", SOLUTION_ROW),
        ("up", SOLUTION_ROW),
        ("down", "docs"),
        ("down", "Sample.App"),
        ("down", "Sample.Library"),
        ("down", "Sample.Library.Tests"),
        ("down", "Sample.Library.Tests"),
        ("up", "Sample.Library"),
    ];

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        window.simulate_keystrokes(key);

        // Assert
        assert_eq!(shell.selected().as_deref(), Some(expected), "step {index}: {key}");
        assert_eq!(shell.focus(&mut window), Focus::Tree, "step {index}: {key}");
    }
}

/// Covers SETREE-033: the selected row is scrolled into view, just as far as needed.
#[test]
fn arrow_keys_when_the_next_row_is_out_of_view_should_scroll_it_into_view() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let names: Vec<String> = (0..100).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.run_on("solution-explorer.select-node", SOLUTION_ROW);
    let top = bounds_of(&mut window, row_selector(0)).top();

    // Act
    window.simulate_keystrokes(&["down"; 60].join(" "));
    window.run_until_parked();

    // Assert
    let selected_row = shell.rows().iter().position(|row| Some(row.trim()) == shell.selected().as_deref()).expect("a row is selected");
    let is_next_drawn = window.debug_bounds(row_selector(selected_row + 2)).is_some();
    let is_drawn = window.debug_bounds(row_selector(selected_row)).is_some();
    window.simulate_keystrokes(&["up"; 60].join(" "));
    window.run_until_parked();
    assert_eq!(selected_row, 60);
    assert!(is_drawn, "the selected row is in view");
    assert!(!is_next_drawn, "the tree scrolled no further than it had to");
    assert_eq!(bounds_of(&mut window, row_selector(0)).top(), top, "back at the top");
}

/// Covers SETREE-033: Enter expands and collapses a node that has children, opens a file, and does nothing to any other node.
#[test]
fn enter_when_the_tree_is_focused_should_do_what_the_selected_node_allows() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on("solution-explorer.select-node", "docs");

    // Act
    window.simulate_keystrokes("enter");
    let expanded = shell.expansion("docs");
    window.simulate_keystrokes("enter");
    let collapsed = shell.expansion("docs");
    shell.run_on("solution-explorer.select-node", SOLUTION_ROW);
    let (rows, status) = (shell.rows(), shell.status());
    window.simulate_keystrokes("enter");
    let on_the_solution = (shell.rows(), shell.status());
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.select-node", "readme.md");
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert_eq!((expanded.as_deref(), collapsed.as_deref()), (Some("expanded"), Some("collapsed")));
    assert_eq!(on_the_solution, (rows, status), "the solution is always expanded");
    assert_eq!(shell.opened(), ["readme.md"]);
    assert_eq!(shell.focus(&mut window), Focus::Document("readme.md".to_owned()));
}

/// Covers SETREE-033 and SESEARCH-026: without a selection and without a solution the keys do no harm.
#[test]
fn keys_when_nothing_is_selected_or_open_should_change_nothing() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = shell.state();

    // Act
    window.simulate_keystrokes("down up enter escape");

    // Assert
    assert_eq!(shell.state(), before);
    assert_eq!(shell.focus(&mut window), Focus::Tree);
}
