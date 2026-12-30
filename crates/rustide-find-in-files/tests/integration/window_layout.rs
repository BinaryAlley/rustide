//! Integration tests for where things are drawn in the windows of Find in Files, beside the measurements of the spec (FINDFILES-004, FINDFILES-017,
//! FINDFILES-020).

use gpui::Modifiers;
use rustide_find_in_files::FIND_WINDOW;
use serde_json::json;

use crate::{
    find_shell::{FIND_ALL, many_files, shop},
    window_shell::{ROWS, SET_CHOICE, SHOW, WindowShell, bounds_of, button, check_box, press, row_selector},
};

/// The buttons that search.
const SEARCH_BUTTONS: [&str; 4] = ["find-in-files.find-previous", "find-in-files.find-next", "find-in-files.skip-file", FIND_ALL];

/// Covers FINDFILES-020: what a new search finds is shown from its beginning, also when the list was at the end of the results before.
#[test]
fn find_all_when_the_list_was_scrolled_down_should_show_the_new_results_from_the_top() {
    // Arrange
    let files = many_files(30);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    windows.main.run_until_parked();
    let middle = bounds_of(&mut windows.main, ROWS).center();
    windows.main.simulate_click(middle, Modifiers::none());
    press(&mut windows.main, "end");
    let was_at_the_top = windows.main.debug_bounds(row_selector(0)).is_some();

    // Act
    windows.shell.find("Price", &[]);
    windows.main.run_until_parked();

    // Assert
    assert!(!was_at_the_top, "the list did not scroll");
    let (rows, first) = (bounds_of(&mut windows.main, ROWS), bounds_of(&mut windows.main, row_selector(0)));
    assert_eq!(first.top(), rows.top());
}

/// Covers FINDFILES-004: every button can be seen and pressed in a docked window, which is narrower.
#[test]
fn window_when_it_is_docked_should_show_all_of_every_button() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(SHOW, &[]);

    // Act
    windows.shell.run("window.dock", &[("toolWindow", FIND_WINDOW.as_str())]);
    windows.main.simulate_resize(gpui::size(gpui::px(1_100.0), gpui::px(900.0)));
    windows.main.run_until_parked();

    // Assert
    let box_bounds = bounds_of(&mut windows.main, "find-window-text");
    let buttons = SEARCH_BUTTONS.map(|command| bounds_of(&mut windows.main, button(command)));
    for (command, bounds) in SEARCH_BUTTONS.iter().zip(buttons) {
        assert!(bounds.left() >= box_bounds.left() && bounds.right() <= box_bounds.right(), "{command}: {bounds:?}, the box: {box_bounds:?}");
    }
    assert!(buttons.iter().take(3).all(|above| above.bottom() < buttons[3].top()), "Find All stands below the others: {buttons:?}");
}

/// Covers FINDFILES-017: the line that says what is wrong moves nothing that the user may be about to click.
#[test]
fn window_when_the_expression_is_not_valid_should_leave_the_controls_where_they_are() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut floating = windows.open_find_window();
    let before = bounds_of(&mut floating, check_box("matchCase"));

    // Act
    for (choice, value) in [("useRegularExpressions", "true"), ("text", "Total(")] {
        windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
    }
    floating.run_until_parked();

    // Assert
    assert_ne!(windows.find_window("message"), json!(null));
    assert_eq!(bounds_of(&mut floating, check_box("matchCase")), before);
}

/// Covers SCROLLBAR-001 and SCROLLBAR-006: a window that is too low for its controls has a scroll bar with an arrow at each end, and one with room for them has
/// none.
#[test]
fn window_when_it_is_too_low_should_have_a_scroll_bar_with_arrows() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut floating = windows.open_find_window();
    let parts = ["find-window-page-scroll-arrow-up", "find-window-page-scroll-thumb", "find-window-page-scroll-arrow-down"];
    let mut drawn_at = |height: f32| {
        floating.simulate_resize(gpui::size(gpui::px(500.0), gpui::px(height)));
        floating.run_until_parked();
        parts.map(|part| floating.debug_bounds(part).is_some())
    };

    // Act
    let (high, low) = (drawn_at(2_000.0), drawn_at(200.0));

    // Assert
    assert_eq!((high, low), ([false; 3], [true; 3]));
}
