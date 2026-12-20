//! Unit tests for putting a window at its place.

use std::cell::Cell;

use gpui::{Context, IntoElement, Render, TestAppContext, Window, WindowVisibility, div};

use crate::{
    FloatingBounds,
    window_placing::{is_near, own_place, put_at, to_bounds, to_place},
};

/// A place on the first monitor.
const PLACE: FloatingBounds = FloatingBounds { x: 100.0, y: 60.0, width: 700.0, height: 500.0 };

/// A window with nothing in it.
struct Blank;

impl Render for Blank {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

#[test]
fn own_place_when_the_window_is_hidden_should_give_none() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_, window) = context.add_window_view(|_, _| Blank);
    let shown = window.update(|opened, _| (own_place(opened), opened.bounds()));
    window.simulate_window_visibility_change(window.windows()[0], WindowVisibility::Hidden);

    // Act
    let hidden = window.update(|opened, _| own_place(opened));

    // Assert
    assert_eq!(shown.0, Some(shown.1));
    assert_eq!(hidden, None);
}

/// A window that the system does not know cannot be moved, and nobody is told that it will be.
#[test]
fn put_at_when_there_is_no_native_window_should_leave_it_where_it_is() {
    // Arrange
    let mut context = TestAppContext::single();
    let window = context.add_window(|_, _| Blank);
    let before = window.update(&mut context, |_, opened, _| opened.bounds()).expect("the window is open");
    let steps = Cell::new(0_usize);

    // Act
    put_at(window, PLACE, 1.5, &mut context.to_async(), |_, _, _, _| steps.set(steps.get() + 1));

    // Assert
    assert_eq!(window.update(&mut context, |_, opened, _| opened.bounds()).ok(), Some(before));
    assert_eq!(steps.get(), 0);
}

#[test]
fn is_near_when_only_rounding_differs_should_be_so() {
    // Arrange
    let cases = [(0.0, true), (0.7, true), (-1.0, true), (1.4, false), (-300.0, false)];

    for (difference, expected) in cases {
        for moved in [FloatingBounds { x: PLACE.x + difference, ..PLACE }, FloatingBounds { height: PLACE.height + difference, ..PLACE }] {
            // Act
            let is_there = is_near(to_bounds(moved), to_bounds(PLACE));

            // Assert
            assert_eq!(is_there, expected, "{moved:?}");
            assert_eq!(to_place(to_bounds(moved)), moved);
        }
    }
}
