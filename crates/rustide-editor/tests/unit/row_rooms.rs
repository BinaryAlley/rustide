//! Unit tests for [`RowRooms`].

use rustide_text::LineIndex;

use crate::RowRooms;

/// Returns rooms of two rows above line 3, of one above line 6 and of four at the end of a text of ten lines.
fn rooms() -> RowRooms {
    RowRooms::new([(3, 2), (6, 1), (10, 4)].map(|(line, rows)| (LineIndex::new(line), rows)))
}

/// Returns how high the rooms above each of the first `count` lines are.
fn heights(rooms: &RowRooms, count: usize) -> Vec<usize> {
    (0..count).map(|line| rooms.rows_above(LineIndex::new(line))).collect()
}

#[test]
fn rows_above_when_there_are_rooms_should_add_those_above_the_line_and_its_own() {
    // Act
    let found = heights(&rooms(), 12);

    // Assert
    assert_eq!(found, [0, 0, 0, 2, 2, 2, 3, 3, 3, 3, 7, 7]);
}

#[test]
fn new_when_rooms_share_a_line_or_have_no_height_should_join_and_leave_them_out() {
    // Act
    let joined = RowRooms::new([(1, 0), (2, 1), (2, 3), (5, 0)].map(|(line, rows)| (LineIndex::new(line), rows)));

    // Assert
    assert_eq!(heights(&joined, 6), [0, 0, 4, 4, 4, 4]);
    assert!(RowRooms::new([(LineIndex::new(1), 0)]).is_empty() && !joined.is_empty());
}

#[test]
fn moved_when_lines_are_put_in_should_move_the_rooms_below_them_alone() {
    // Act
    let moved = rooms().moved(LineIndex::new(4), 10, 12);

    // Assert
    assert_eq!(heights(&moved, 13), [0, 0, 0, 2, 2, 2, 2, 2, 3, 3, 3, 3, 7]);
}

#[test]
fn moved_when_lines_are_removed_should_keep_the_height_of_all_rooms() {
    // Act
    let moved = rooms().moved(LineIndex::new(2), 10, 4);

    // Assert
    assert_eq!(moved.rows_above(LineIndex::new(4)), 7);
    assert_eq!(moved.rows_above(LineIndex::new(1)), 0);
}
