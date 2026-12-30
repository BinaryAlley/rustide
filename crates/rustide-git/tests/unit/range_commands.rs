//! Unit tests for the lines that staging and reverting a range act on (GITLINK-046).

use std::sync::atomic::AtomicBool;

use rustide_text::{LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use super::parts_in;

/// What a case is about, its range of lines, and the number of each difference in it with its lines at the right.
type Case = (&'static str, usize, usize, &'static [(usize, usize, usize)]);

/// Covers GITLINK-046 and COMPARE-083: of added and changed lines only those in the range are taken, and lines that were removed belong to the lines right
/// above and below their place.
#[test]
fn parts_in_when_the_range_meets_differences_should_cut_them_down_to_it() {
    // Arrange
    let texts = ["a\nb\ngone\nc\nd\n", "a\nb\nc\nX\nY\nZ\nd\n"].map(|text| TextSnapshot::new(text, TextVersion::default()));
    let [left, right] = &texts;
    let comparison = TextComparison::try_new(left, right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let cases: [Case; 7] = [
        ("an equal line", 0, 1, &[]),
        ("the line above the removed one", 1, 2, &[(0, 2, 2)]),
        ("the line below the removed one", 2, 3, &[(0, 2, 2)]),
        ("one added line", 4, 5, &[(1, 4, 5)]),
        ("two added lines and an equal one", 4, 7, &[(1, 4, 6)]),
        ("everything", 0, 8, &[(0, 2, 2), (1, 3, 6)]),
        ("the last line", 6, 7, &[]),
    ];

    for (case, first, end, expected) in cases {
        // Act
        let parts = parts_in(&comparison, &(LineIndex::new(first)..LineIndex::new(end)));

        // Assert
        let found: Vec<_> = parts.iter().map(|(index, part)| (*index, part.right_lines.start.get(), part.right_lines.end.get())).collect();
        assert_eq!(found, expected, "case: {case}");
    }
}
