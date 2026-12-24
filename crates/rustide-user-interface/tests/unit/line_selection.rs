//! Unit tests for [`LineSelection`].

use super::LineSelection;

/// Covers TESTEXP-050 and FILECMD-043: each line has its part of the selection, whichever way the mouse went, and never more than the line is long.
#[test]
fn range_in_when_the_selection_spans_lines_should_return_the_part_of_each() {
    // Arrange
    let selections = [LineSelection { anchor: (1, 2), head: (3, 4) }, LineSelection { anchor: (3, 4), head: (1, 2) }];

    // Act
    let ranges = selections.map(|selection| [(0, 10), (1, 10), (2, 5), (3, 10), (3, 1), (4, 10)].map(|(line, length)| selection.range_in(line, length)));

    // Assert
    let expected = [None, Some((2..10, true)), Some((0..5, true)), Some((0..4, false)), Some((0..1, false)), None];
    assert_eq!(ranges, [expected.clone(), expected]);
}

#[test]
fn range_in_when_both_places_are_the_same_should_return_none() {
    // Arrange
    let selection = LineSelection { anchor: (2, 3), head: (2, 3) };

    // Act
    let range = selection.range_in(2, 10);

    // Assert
    assert_eq!(range, None);
}
