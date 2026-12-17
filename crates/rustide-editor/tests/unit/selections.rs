//! Unit tests for [`Selections`].

use rustide_text::ByteOffset;

use crate::{Selection, Selections};

/// Returns the selection from `anchor` to `head`.
fn selection(anchor: usize, head: usize) -> Selection {
    Selection::new(ByteOffset::new(anchor), ByteOffset::new(head))
}

#[test]
fn from_selections_when_selections_touch_or_overlap_should_merge_them_in_text_order() {
    // Arrange
    let given = [selection(10, 12), selection(0, 2), selection(2, 4), selection(11, 15), selection(20, 20)];

    // Act
    let selections = Selections::from_selections(given, 3);

    // Assert
    let all: Vec<Selection> = selections.all().collect();
    assert_eq!(all, [selection(0, 4), selection(10, 15), selection(20, 20)], "EDITOR-100: touching selections merge");
    assert_eq!(selections.primary(), selection(10, 15), "the merged selection holding the primary one is primary");
    assert_eq!(selections.primary_index(), 1);
    assert_eq!(selections.count(), 3);
    assert!(!selections.is_single());
}

#[test]
fn from_selections_when_the_primary_one_points_backward_should_keep_its_direction() {
    // Arrange
    let given = [selection(0, 5), selection(8, 3)];

    // Act
    let selections = Selections::from_selections(given, 1);

    // Assert
    assert_eq!(selections.primary(), selection(8, 0));
}

#[test]
fn from_selections_when_empty_should_give_one_caret_at_the_start() {
    // Act
    let selections = Selections::from_selections([], 0);

    // Assert
    assert_eq!(selections, Selections::default());
    assert!(selections.is_single());
}

#[test]
fn overlapping_when_a_range_is_given_should_give_the_selections_reaching_into_it() {
    // Arrange
    let selections = Selections::from_selections([selection(0, 2), selection(5, 9), selection(12, 12), selection(20, 30)], 0);

    // Act
    let found: Vec<Selection> = selections.overlapping(ByteOffset::new(9)..ByteOffset::new(12)).map(|(each, _)| each).collect();

    // Assert
    assert_eq!(found, [selection(5, 9), selection(12, 12)]);
}
