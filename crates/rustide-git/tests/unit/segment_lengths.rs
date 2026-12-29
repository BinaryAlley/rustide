//! Unit tests for [`SegmentLengths`].

use proptest::prelude::*;

use super::SegmentLengths;

/// Returns where the piece `index` starts, counted one by one.
fn counted_start(lengths: &[usize], index: usize) -> usize {
    lengths.iter().take(index).sum()
}

/// Returns the piece that has the character after `offset`, looked for one by one.
fn counted_piece(lengths: &[usize], offset: usize) -> usize {
    let holds = |index: &usize| (counted_start(lengths, *index)..counted_start(lengths, *index + 1)).contains(&offset);
    let last = lengths.iter().rposition(|length| *length > 0).unwrap_or(lengths.len() - 1);
    (0..lengths.len()).find(holds).unwrap_or(last)
}

#[test]
fn at_when_pieces_are_empty_should_skip_them() {
    // Arrange
    let lengths = SegmentLengths::new(vec![2, 0, 0, 3, 0]);

    // Act
    let pieces = [0, 1, 2, 4, 5, 9].map(|offset| lengths.at(offset));

    // Assert
    assert_eq!(pieces, [0, 0, 3, 3, 3, 3]);
}

#[test]
fn length_when_there_is_no_such_piece_should_be_zero() {
    // Arrange
    let lengths = SegmentLengths::new(vec![2]);

    // Act
    let found = [lengths.length(0), lengths.length(1)];

    // Assert
    assert_eq!(found, [2, 0]);
}

proptest! {
    #[test]
    fn set_should_leave_what_counting_one_by_one_finds(
        lengths in prop::collection::vec(0_usize..5, 1..40),
        changes in prop::collection::vec((any::<prop::sample::Index>(), 0_usize..9), 0..20),
    ) {
        // Arrange
        let mut expected = lengths.clone();
        let mut found = SegmentLengths::new(lengths);

        // Act
        for (index, length) in &changes {
            let index = index.index(expected.len());
            expected[index] = *length;
            found.set(index, *length);
        }

        // Assert
        let total = counted_start(&expected, expected.len());
        for index in 0..=expected.len() {
            prop_assert_eq!(found.start(index), counted_start(&expected, index));
        }
        for offset in 0..=total + 1 {
            prop_assert_eq!(found.at(offset), counted_piece(&expected, offset));
        }
    }
}
