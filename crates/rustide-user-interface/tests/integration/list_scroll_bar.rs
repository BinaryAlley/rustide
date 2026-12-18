//! Integration tests for the scroll bar of a list, on the Undo list (UNDOREDO-025, UNDOREDO-026).

use gpui::{Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};
use serde_json::Value;

use crate::undo_shell::{UndoShell, bounds_of, click};

/// Opens the Undo list of a document with `count` steps.
fn open_list(count: usize) -> Result<(UndoShell, VisualTestContext, String), String> {
    let mut shell = UndoShell::new()?;
    let mut window = shell.open_window();
    let document = shell.open("scrolled.txt");
    shell.edit(&document, &vec!["Typing"; count]);
    click(&mut window, "edit.undo-list-drop-down");
    Ok((shell, window, document))
}

/// Moves the pointer to `position` with `button` held down, or none.
fn drag_to(window: &mut VisualTestContext, position: Point<Pixels>, button: Option<MouseButton>) {
    window.simulate_mouse_move(position, button, Modifiers::none());
    window.run_until_parked();
}

/// Returns how many rows of the Undo list are selected, 0 when it is closed.
fn selected_count(shell: &UndoShell) -> Option<u64> {
    shell.state("shell.undo-steps").get("selectedCount").and_then(Value::as_u64)
}

#[test]
fn simulate_mouse_move_when_the_thumb_is_dragged_should_scroll_the_list_and_select_nothing() {
    // Arrange
    let (shell, mut window, document) = open_list(60).expect("the shell can be set up");
    let bar = bounds_of(&mut window, "undo-list-scroll-bar");
    let start = point(bar.center().x, bar.top() + px(5.0));

    // Act
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    drag_to(&mut window, point(bar.left() - px(60.0), bar.bottom()), Some(MouseButton::Left));
    let is_last_drawn = window.debug_bounds("undo-list-row-59").is_some();
    let is_first_drawn = window.debug_bounds("undo-list-row-0").is_some();
    window.simulate_mouse_up(point(bar.left() - px(60.0), bar.bottom()), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let while_open = selected_count(&shell);
    drag_to(&mut window, bar.origin + point(px(-60.0), px(3.0)), None);

    // Assert
    assert!(is_last_drawn && !is_first_drawn, "the list is scrolled to its end, with the pointer beside the scroll bar");
    assert_eq!((while_open, shell.taken(&document)), (Some(1), vec![]), "dragging selects no row and chooses none");
    assert!(selected_count(&shell) > Some(50) && window.debug_bounds("undo-list-row-59").is_some(), "the thumb was let go, so the pointer selects again");
}

#[test]
fn simulate_mouse_move_when_the_button_was_released_outside_the_window_should_end_the_drag() {
    // Arrange
    let (_shell, mut window, _document) = open_list(60).expect("the shell can be set up");
    let bar = bounds_of(&mut window, "undo-list-scroll-bar");
    window.simulate_mouse_down(point(bar.center().x, bar.top() + px(5.0)), MouseButton::Left, Modifiers::none());

    // Act
    drag_to(&mut window, bar.center(), None);
    drag_to(&mut window, point(bar.center().x, bar.bottom()), Some(MouseButton::Left));

    // Assert
    assert!(window.debug_bounds("undo-list-row-0").is_some(), "the list did not scroll");
}

#[test]
fn simulate_click_when_the_bar_is_clicked_below_its_thumb_should_leave_the_list_as_it_is() {
    // Arrange
    let (shell, mut window, document) = open_list(60).expect("the shell can be set up");
    let bar = bounds_of(&mut window, "undo-list-scroll-bar");

    // Act
    window.simulate_click(point(bar.center().x, bar.bottom() - px(3.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((selected_count(&shell), shell.taken(&document)), (Some(1), vec![]));
    assert!(window.debug_bounds("undo-list-row-0").is_some());
}
