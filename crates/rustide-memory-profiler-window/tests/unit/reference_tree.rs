//! Unit tests for the rows of a [`ReferenceTree`](crate::reference_tree::ReferenceTree).

use rustide_heap_snapshot::ObjectNumber;

use crate::reference_tree::{MOST_HOLDERS, NodeKind, counted, cut};

/// Covers MEMPROF-081: several references to the same object are one row with their number.
#[test]
fn counted_when_an_object_is_there_twice_should_give_one_row() {
    // Act
    let rows = counted(&[9, 4, 9]);

    // Assert
    assert_eq!(rows, [(NodeKind::Object(ObjectNumber::new(4)), 1), (NodeKind::Object(ObjectNumber::new(9)), 2)]);
}

/// Covers MEMPROF-082: the list is cut off after 10,000, and says how many there are.
#[test]
fn cut_when_there_are_more_than_are_listed_should_end_with_how_many_there_are() {
    // Arrange
    let row = (NodeKind::Object(ObjectNumber::new(1)), 1);

    // Act
    let (just_fits, too_many) = (cut(vec![row; MOST_HOLDERS]), cut(vec![row; MOST_HOLDERS + 1]));

    // Assert
    assert_eq!((just_fits.len(), just_fits.last()), (MOST_HOLDERS, Some(&row)));
    assert_eq!((too_many.len(), too_many.last()), (MOST_HOLDERS + 1, Some(&(NodeKind::Cut(MOST_HOLDERS + 1), 0))));
}
