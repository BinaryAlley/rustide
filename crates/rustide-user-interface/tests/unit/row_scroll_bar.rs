//! Unit tests for [`RowsInView`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::TestAppContext;

use super::RowsInView;
use crate::{ScrollDirection, ScrollMovement};

/// Returns nine rows in view of `row_count`, from `first_row` on, and by how many rows the list was scrolled.
fn rows(first_row: usize, row_count: usize) -> (RowsInView, Rc<RefCell<Vec<isize>>>) {
    let scrolled = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&scrolled);
    let scroll = Rc::new(move |rows, _: &mut gpui::App| noted.borrow_mut().push(rows));
    (RowsInView { first_row: Rc::new(Cell::new(first_row)), visible_rows: 9, row_count, scroll }, scrolled)
}

/// Covers SCROLLBAR-005: a list whose rows all have room has nothing to scroll.
#[test]
fn extent_when_all_rows_are_in_view_should_be_none() {
    for (row_count, is_scrolled) in [(0, false), (9, false), (10, true)] {
        assert_eq!(rows(0, row_count).0.extent().is_some(), is_scrolled, "{row_count}");
    }
}

/// Covers SCROLLBAR-010, SCROLLBAR-011 and SCROLLBAR-013: an arrow scrolls by a row, a press beside the thumb by what is in view, and nothing goes past an end.
#[test]
fn move_by_when_asked_should_scroll_by_rows_and_stop_at_the_ends() {
    let (back, onward) = (ScrollDirection::Back, ScrollDirection::Onward);
    let cases = [
        (50, ScrollMovement::Step(onward), Some(1)),
        (50, ScrollMovement::Step(back), Some(-1)),
        (50, ScrollMovement::Page(onward), Some(9)),
        (50, ScrollMovement::Page(back), Some(-9)),
        (4, ScrollMovement::Page(back), Some(-4)),
        (88, ScrollMovement::Page(onward), Some(3)),
        (50, ScrollMovement::To(1.0), Some(41)),
        (50, ScrollMovement::To(0.0), Some(-50)),
        (0, ScrollMovement::Step(back), None),
        (91, ScrollMovement::Step(onward), None),
    ];
    let context = TestAppContext::single();
    for (first_row, movement, expected) in cases {
        // Arrange
        let (list, scrolled) = rows(first_row, 100);

        // Act
        let has_moved = context.update(|app| list.move_by(movement, app));

        // Assert
        assert_eq!((has_moved, scrolled.take()), (expected.is_some(), expected.into_iter().collect()), "{movement:?} from {first_row}");
    }
}

/// Covers SCROLLBAR-012: a second step before the list was drawn again goes on from the first.
#[test]
fn move_by_when_called_twice_should_go_on_from_where_the_list_goes() {
    // Arrange
    let (list, scrolled) = rows(90, 100);
    let context = TestAppContext::single();

    // Act
    let has_moved = [(); 2].map(|()| context.update(|app| list.move_by(ScrollMovement::Step(ScrollDirection::Onward), app)));

    // Assert
    assert_eq!((has_moved, scrolled.take()), ([true, false], vec![1]));
}
