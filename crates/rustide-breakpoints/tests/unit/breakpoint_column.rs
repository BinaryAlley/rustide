//! Unit tests for [`BreakpointColumn`].

use rustide_user_interface::ColumnArrangement;

use super::*;

/// Covers BREAKPOINT-061: every column but File is shown at first, and toggling twice gives the first arrangement back.
#[test]
fn toggled_in_when_called_twice_should_show_the_same_columns_again() {
    // Arrange
    let first = ColumnArrangement::DEFAULT;
    let shown_at_first = BreakpointColumn::shown(&first);

    for column in [BreakpointColumn::Labels, BreakpointColumn::Condition, BreakpointColumn::HitCount, BreakpointColumn::File] {
        // Act
        let once = column.toggled_in(first.clone()).expect("the column can be hidden");
        let twice = column.toggled_in(once.clone()).expect("the column can be hidden");

        // Assert
        assert_ne!(column.is_hidden(&first), column.is_hidden(&once), "{column:?}");
        assert_eq!(BreakpointColumn::shown(&twice), shown_at_first, "{column:?}");
    }
    assert_eq!(shown_at_first, [BreakpointColumn::Name, BreakpointColumn::Labels, BreakpointColumn::Condition, BreakpointColumn::HitCount]);
}

/// Covers BREAKPOINT-061: the column with the check boxes cannot be hidden.
#[test]
fn toggled_in_when_the_column_is_the_name_should_refuse() {
    // Act
    let refused = BreakpointColumn::Name.toggled_in(ColumnArrangement::DEFAULT);

    // Assert
    assert!(refused.is_err(), "{refused:?}");
}

/// Covers BREAKPOINT-074: a column is found by its id alone, and the refusal of another names those that there are.
#[test]
fn from_argument_when_called_should_find_each_column_by_its_id() {
    // Act
    let found = BreakpointColumn::ALL.map(|column| BreakpointColumn::from_argument(column.id()));
    let refused = BreakpointColumn::from_argument("Name").expect_err("the ids are written small");

    // Assert
    assert_eq!(found, BreakpointColumn::ALL.map(Ok));
    assert!(BreakpointColumn::ALL.iter().all(|column| refused.contains(column.id())), "{refused}");
}
