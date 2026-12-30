//! Unit tests for [`Scrolled`] and what a scroll bar scrolls.

use std::{cell::Cell, rc::Rc};

use gpui::{AppContext as _, Axis, Bounds, Pixels, Point, TestAppContext, point, px, size};
use rustide_theme::Theme;

use super::{ScrollSource, Scrolled, extent_of};
use crate::{ActiveTheme, ScrollDirection, ScrollMovement};

/// A place 100 by 200 pixels large, whose contents are larger.
#[derive(Debug, Clone)]
struct FakeScrolled {
    /// How much further the contents go.
    beyond: Point<Pixels>,
    /// How far it is scrolled.
    offset: Rc<Cell<Point<Pixels>>>,
}

impl Scrolled for FakeScrolled {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.beyond
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.offset.get()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.offset.set(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        Bounds::new(point(px(7.0), px(9.0)), size(px(100.0), px(200.0)))
    }
}

/// Returns a place scrolled by `right` and `down`, whose contents go `beyond` further.
fn scrolled(beyond: (f32, f32), right: f32, down: f32) -> FakeScrolled {
    FakeScrolled { beyond: point(px(beyond.0), px(beyond.1)), offset: Rc::new(Cell::new(point(px(-right), px(-down)))) }
}

/// Covers SCROLLBAR-005: there is something to scroll only in the direction in which the contents do not fit.
#[test]
fn extent_of_when_the_contents_fit_in_one_direction_should_be_none_for_it() {
    // Arrange
    let place = scrolled((0.0, 600.0), 0.0, 300.0);

    // Act
    let extents = [Axis::Horizontal, Axis::Vertical].map(|axis| extent_of(&place, axis));

    // Assert
    let [None, Some(down)] = extents else { panic!("{extents:?}") };
    assert!((down.position - 0.5).abs() < 0.001 && (down.visible_share - 0.25).abs() < 0.001, "{down:?}");
}

/// Covers SCROLLBAR-010, SCROLLBAR-011 and SCROLLBAR-013: each movement goes its way along its direction only, stops at the ends, and says whether it moved.
#[test]
fn scroll_when_asked_should_move_along_its_direction_and_stop_at_the_ends() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let metrics = Theme::dark().metrics;
    let (row, side) = (metrics.scroll_arrow_row_step.get(), metrics.scroll_arrow_side_step.get());
    let (back, onward) = (ScrollDirection::Back, ScrollDirection::Onward);
    let view = context.new(|_| ());
    let cases = [
        (Axis::Vertical, ScrollMovement::Step(onward), (50.0, 300.0 + row)),
        (Axis::Vertical, ScrollMovement::Step(back), (50.0, 300.0 - row)),
        (Axis::Vertical, ScrollMovement::Page(onward), (50.0, 500.0)),
        (Axis::Vertical, ScrollMovement::To(1.0), (50.0, 600.0)),
        (Axis::Vertical, ScrollMovement::To(0.5), (50.0, 300.0)),
        (Axis::Horizontal, ScrollMovement::Step(onward), (50.0 + side, 300.0)),
        (Axis::Horizontal, ScrollMovement::Page(back), (0.0, 300.0)),
        (Axis::Horizontal, ScrollMovement::Page(onward), (100.0, 300.0)),
    ];
    for (axis, movement, (right, down)) in cases {
        let place = scrolled((100.0, 600.0), 50.0, 300.0);

        // Act
        let has_moved = view.update(&mut context, |shown, view_context| place.scroll(axis, movement, shown, view_context));

        // Assert
        assert_eq!(place.current_offset(), point(px(-right), px(-down)), "{axis:?} {movement:?}");
        assert_eq!(has_moved, (right, down) != (50.0, 300.0), "{axis:?} {movement:?}");
    }
}

/// Covers SCROLLBAR-010: an arrow goes a row where all rows have one height.
#[test]
fn with_rows_of_when_an_arrow_is_pressed_should_scroll_by_a_row() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let view = context.new(|_| ());
    let place = scrolled((0.0, 600.0), 0.0, 0.0);

    // Act
    let rows = place.with_rows_of(px(31.0));
    let has_moved =
        view.update(&mut context, |shown, view_context| rows.scroll(Axis::Vertical, ScrollMovement::Step(ScrollDirection::Onward), shown, view_context));

    // Assert
    assert_eq!((has_moved, place.current_offset(), rows.viewport()), (true, point(px(0.0), px(-31.0)), place.viewport()));
}
