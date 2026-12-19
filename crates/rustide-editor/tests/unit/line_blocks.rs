//! Unit tests for [`replace_lines`] and [`blocks_of`].

use std::{ops::Range, sync::Arc};

use crate::line_blocks::{LineBlock, MAXIMUM_BLOCK_LENGTH, blocks_of, replace_lines};

/// Lines that are numbers.
#[derive(Debug, Clone)]
struct Numbers(Vec<usize>);

impl LineBlock for Numbers {
    type Line = usize;

    fn new(lines: Vec<usize>) -> Self {
        Self(lines)
    }

    fn line_count(&self) -> usize {
        self.0.len()
    }

    fn into_lines(self) -> Vec<usize> {
        self.0
    }
}

/// Lines that go, and those that come.
type Change = (Range<usize>, Vec<usize>);

/// Returns the lines of `blocks`, after looking that none is empty or too long.
fn lines_of(blocks: &[Arc<Numbers>]) -> Vec<usize> {
    assert!(
        blocks.iter().all(|block| (1..=MAXIMUM_BLOCK_LENGTH).contains(&block.0.len())),
        "{:?}",
        blocks.iter().map(|block| block.0.len()).collect::<Vec<_>>()
    );
    blocks.iter().flat_map(|block| block.0.iter().copied()).collect()
}

#[test]
fn replace_lines_when_lines_come_and_go_should_give_what_a_list_gives() {
    let length = 4 * MAXIMUM_BLOCK_LENGTH + 7;
    let full = MAXIMUM_BLOCK_LENGTH;
    let cases: [Vec<Change>; 10] = [
        vec![],
        vec![(0..0, vec![9])],
        vec![(length..length, vec![9, 8])],
        vec![(5..6, vec![])],
        vec![(full - 1..full + 1, vec![9])],
        vec![(full..2 * full, vec![])],
        vec![(10..3 * full + 1, vec![9; 3])],
        vec![(0..length, vec![])],
        vec![(3..4, vec![9; 5_000]), (4..5, vec![8; 2]), (2 * full..2 * full, vec![7])],
        (0..length).map(|line| (line..line + 1, vec![line; line % 3])).collect(),
    ];
    for (number, changes) in cases.into_iter().enumerate() {
        // Arrange
        let lines: Vec<usize> = (0..length).collect();
        let mut blocks: Vec<Arc<Numbers>> = blocks_of(lines.clone());
        let mut expected = lines;
        for (range, new_lines) in changes.iter().rev() {
            expected.splice(range.clone(), new_lines.iter().copied());
        }

        // Act
        replace_lines(&mut blocks, changes);

        // Assert
        assert!(lines_of(&blocks) == expected, "case {number}");
    }
}

#[test]
fn replace_lines_when_a_copy_is_kept_should_leave_it_and_share_the_untouched_blocks() {
    // Arrange
    let lines: Vec<usize> = (0..10 * MAXIMUM_BLOCK_LENGTH).collect();
    let copy: Vec<Arc<Numbers>> = blocks_of(lines.clone());
    let mut blocks = copy.clone();
    let touched = 3 * MAXIMUM_BLOCK_LENGTH + 5;

    // Act
    replace_lines(&mut blocks, [(touched..touched + 1, [9, 9])]);

    // Assert
    assert_eq!(lines_of(&copy), lines);
    assert_eq!(blocks.iter().filter(|block| copy.iter().any(|old| Arc::ptr_eq(old, block))).count(), 9);
}
