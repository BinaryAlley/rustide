//! Integration tests for dragging a watch in a list that is longer than its window (VARIABLES-132).

use gpui::{Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};

use crate::watch_shell::WatchShell;

/// How many watches there are, more than the window has room for.
const WATCHES: usize = 200;

/// Returns the positions of the first and the last row of Watch 1 that are drawn.
///
/// # Errors
///
/// Returns that there is none.
fn drawn_rows(window: &mut VisualTestContext) -> Result<(usize, usize), String> {
    let mut drawn = (0..WATCHES).filter(|index| window.debug_bounds(selector_of(*index)).is_some());
    let first = drawn.next().ok_or("no row is drawn")?;
    Ok((first, drawn.last().unwrap_or(first)))
}

/// Returns the name of the row at `index` for the tests.
fn selector_of(index: usize) -> &'static str {
    // The window takes only names that last as long as the program.
    format!("watch-1-row-{index}").leak()
}

/// Moves the pointer to and fro at `place` with the pressed button, ten times.
fn move_about(window: &mut VisualTestContext, place: Point<Pixels>) {
    for step in 0_u8..10 {
        window.simulate_mouse_move(place + point(px(f32::from(step % 2)), px(0.0)), Some(MouseButton::Left), Modifiers::none());
        window.run_until_parked();
    }
}

/// Covers VARIABLES-132: while the pointer moves beyond the lower or the upper edge of the rows with a dragged watch, the list scrolls by one row with each
/// move.
#[test]
fn drag_when_the_pointer_is_beyond_an_edge_should_scroll_the_list() {
    // Arrange
    let mut watched = WatchShell::new().expect("the shell can be set up");
    for number in 0..WATCHES {
        watched.shell.run("watch.add", &[("expression", &format!("value{number}")), ("window", "watch-1")]);
    }
    let mut window = watched.shell.open_window();
    watched.shell.run("view.watch-1", &[]);
    let first_name = watched.names().first().cloned().unwrap_or_default();
    watched.shell.run("variables.select-row", &[("row", &watched.id_of(&first_name)), ("window", "watch-1")]);
    window.run_until_parked();
    let (first, last) = drawn_rows(&mut window).expect("the list is drawn");
    let top = window.debug_bounds(selector_of(first)).expect("the first row is drawn");
    let bottom = window.debug_bounds(selector_of(last)).expect("the last row is drawn");
    let start = top.center();

    // Act
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    move_about(&mut window, point(start.x + px(6.0), start.y));
    move_about(&mut window, point(start.x, bottom.bottom() + px(4.0)));
    let below = drawn_rows(&mut window).expect("the list is drawn");
    move_about(&mut window, point(start.x, top.top() - px(4.0)));
    let above = drawn_rows(&mut window).expect("the list is drawn");
    window.simulate_mouse_up(point(start.x, top.top() - px(4.0)), MouseButton::Left, Modifiers::none());

    // Assert
    assert!(first == 0 && last + 10 < WATCHES, "the list is longer than its window: {last}");
    assert!(below.1 >= last + 5 && below.1 <= last + 11, "it goes down row by row: from {last} to {}", below.1);
    assert_eq!(above.0, 0, "it goes up again");
}
