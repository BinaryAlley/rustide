//! Unit tests for [`ComparisonSelection`].

use rustide_text::{LineComparison, TextSnapshot, TextVersion};

use crate::{comparison_selection::ComparisonSelection, open_comparison::ComparisonSide};

/// Covers FILECMD-043: whichever way the mouse went, the text between both places is marked, without gaps.
#[test]
fn text_when_called_should_return_what_is_between_both_places() {
    // Arrange
    let [left, right] = ["one\ntwo\nfour", "one\n2\n3\nfour"].map(|text| TextSnapshot::new(text, TextVersion::default()));
    let comparison = LineComparison::new(&left, &right);
    let cases = [
        (ComparisonSide::Left, (0, 1), (3, 2), Some("ne\ntwo\nfo")),
        (ComparisonSide::Right, (3, 2), (0, 1), Some("ne\n2\n3\nfo")),
        (ComparisonSide::Right, (1, 0), (1, 1), Some("2")),
        (ComparisonSide::Left, (1, 1), (1, 1), None),
        (ComparisonSide::Left, (2, 0), (2, 0), None),
        (ComparisonSide::Left, (3, 2), (3, 900), Some("ur")),
    ];
    for (side, anchor, head, expected) in cases {
        // Act
        let text = if side == ComparisonSide::Left { &left } else { &right };
        let copied = ComparisonSelection { side, anchor, head }.text(comparison.rows(), text);

        // Assert
        assert_eq!(copied.as_deref(), expected, "{side:?} {anchor:?} {head:?}");
    }
}

#[test]
fn range_in_when_the_mark_goes_on_in_the_next_row_should_say_so() {
    // Arrange
    let selection = ComparisonSelection { side: ComparisonSide::Left, anchor: (1, 2), head: (3, 4) };

    // Act
    let ranges = [0, 1, 2, 3, 4].map(|row| selection.range_in(row, 10));

    // Assert
    assert_eq!(ranges, [None, Some((2..10, true)), Some((0..10, true)), Some((0..4, false)), None]);
}
