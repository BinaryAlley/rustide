//! Unit tests for the window "Code Coverage".

use rustide_user_interface::{ColumnSorting, SortDirection};

use crate::{
    coverage_columns::{LINE_COVERAGE, NAME},
    coverage_window::next_sorting,
};

/// Covers COVERAGE-053: a heading sorts upwards, then downwards, then upwards again, and another one begins upwards.
#[test]
fn next_sorting_when_a_heading_is_clicked_should_turn_the_order_around() {
    // Arrange
    let start = ColumnSorting { column: NAME, direction: SortDirection::Up };

    // Act
    let second = next_sorting(start, NAME);
    let third = next_sorting(second, NAME);
    let other = next_sorting(second, LINE_COVERAGE);

    // Assert
    assert_eq!((second.direction, third.direction, other.direction), (SortDirection::Down, SortDirection::Up, SortDirection::Up));
    assert_eq!(other.column, LINE_COVERAGE);
}
