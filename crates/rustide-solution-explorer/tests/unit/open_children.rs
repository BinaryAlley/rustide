//! Unit tests for [`OpenChildren`].

use std::collections::BTreeMap;

use proptest::{collection, prelude::*};

use crate::open_children::OpenChildren;

/// Returns the children whose positions and numbers of rows are `counts`, built all at once.
fn built(counts: &BTreeMap<usize, usize>) -> OpenChildren {
    let mut children = OpenChildren::default();
    for (position, row_count) in counts.iter().rev() {
        children.add_before(*position, *row_count);
    }
    children.finish();
    children
}

/// Returns the children whose positions and numbers of rows are `changes`, recorded one after the other.
fn changed(children: &OpenChildren, changes: &[(usize, usize)]) -> OpenChildren {
    let mut after = children.clone();
    for (position, row_count) in changes {
        after.set_row_count(*position, *row_count);
    }
    after
}

/// Returns the place of each row of the first `child_count` children, of which those in `counts` have that many rows below them, by going through all of them.
fn places(counts: &BTreeMap<usize, usize>, child_count: usize) -> Vec<(usize, usize)> {
    (0..child_count).flat_map(|position| (0..=counts.get(&position).copied().unwrap_or(0)).map(move |rows_after| (position, rows_after))).collect()
}

#[test]
fn place_of_when_no_child_has_rows_should_return_the_child_at_the_row() {
    // Arrange
    let children = OpenChildren::default();

    for row in [0, 1, 7, usize::MAX] {
        // Act
        let place = children.place_of(row);

        // Assert
        assert_eq!(place, (row, 0));
    }
    assert_eq!((children.row_count(), children.rows_before(usize::MAX)), (0, 0));
}

#[test]
fn place_of_when_one_child_has_rows_should_find_those_before_at_below_and_after_it() {
    // Arrange
    let children = built(&BTreeMap::from([(2, 3)]));
    let cases = [(0, (0, 0)), (1, (1, 0)), (2, (2, 0)), (3, (2, 1)), (5, (2, 3)), (6, (3, 0)), (usize::MAX, (usize::MAX - 3, 0))];

    for (row, expected) in cases {
        // Act
        let place = children.place_of(row);

        // Assert
        assert_eq!(place, expected, "row {row}");
    }
}

#[test]
fn rows_before_when_called_should_count_the_rows_below_earlier_children_only() {
    // Arrange
    let children = built(&BTreeMap::from([(1, 10), (4, 5)]));
    let cases = [(0, 0), (1, 0), (2, 10), (4, 10), (5, 15), (usize::MAX, 15)];

    for (position, expected) in cases {
        // Act
        let row_count = children.rows_before(position);

        // Assert
        assert_eq!(row_count, expected, "position {position}");
    }
}

#[test]
fn set_row_count_when_a_child_is_collapsed_and_expanded_again_should_forget_and_count_its_rows() {
    // Arrange
    let mut children = built(&BTreeMap::from([(0, 2), (1, 4), (2, 8)]));

    // Act
    children.set_row_count(1, 0);
    let collapsed = (children.row_count(), children.rows_before(2), children.place_of(3), children.place_of(4));
    children.set_row_count(1, 4);

    // Assert
    assert_eq!(collapsed, (10, 2, (1, 0), (2, 0)));
    assert_eq!((children.row_count(), children.rows_before(2), children.place_of(4)), (14, 6, (1, 1)));
}

#[test]
fn set_row_count_when_an_unknown_child_has_no_rows_should_change_nothing() {
    // Arrange
    let mut children = built(&BTreeMap::from([(5, 2)]));

    // Act
    children.set_row_count(3, 0);

    // Assert
    assert_eq!((children.row_count(), children.rows_before(5), children.place_of(6)), (2, 0, (5, 1)));
}

/// Returns a strategy for the numbers of rows below some of the first 24 children.
fn row_counts() -> impl Strategy<Value = BTreeMap<usize, usize>> {
    collection::btree_map(0..24_usize, 0..5_usize, 0..=24)
}

proptest! {
    #[test]
    fn set_row_count_when_any_children_change_should_agree_with_going_through_all_of_them(
        counts in row_counts(),
        changes in collection::vec((0..24_usize, 0..5_usize), 0..=32),
    ) {
        // Arrange
        let before = built(&counts);
        let mut expected_counts = counts;
        expected_counts.extend(changes.iter().copied());

        // Act
        let children = changed(&before, &changes);

        // Assert
        let expected = places(&expected_counts, 30);
        prop_assert_eq!(children.row_count(), expected_counts.values().sum::<usize>());
        prop_assert_eq!((0..expected.len()).map(|row| children.place_of(row)).collect::<Vec<_>>(), expected);
        for position in 0..=30 {
            prop_assert_eq!(children.rows_before(position), expected_counts.range(..position).map(|(_, row_count)| row_count).sum::<usize>());
        }
    }
}
