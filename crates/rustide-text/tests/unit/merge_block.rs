//! Unit tests for [`MergeBlock`].

use super::MergeBlockKind;
use crate::{LineIndex, MergeBlock, MergeSide};

/// Returns a block of `kind` whose versions stand at different lines.
fn block(kind: MergeBlockKind) -> MergeBlock {
    let line = LineIndex::new;
    MergeBlock { kind, common: line(1)..line(2), incoming: line(3)..line(5), current: line(6)..line(6), has_deleted_side: false }
}

#[test]
fn lines_should_return_those_of_the_side() {
    // Arrange
    let block = block(MergeBlockKind::Conflict);

    // Act
    let lines = [MergeSide::Incoming, MergeSide::Current].map(|side| block.lines(side).clone());

    // Assert
    assert_eq!(lines, [block.incoming, block.current]);
}

/// Covers MERGEEDITOR-030.
#[test]
fn offers_should_name_the_sides_that_have_a_box() {
    // Arrange
    let kinds = [MergeBlockKind::Conflict, MergeBlockKind::Incoming, MergeBlockKind::Current, MergeBlockKind::Both];

    // Act
    let offered = kinds.map(|kind| (block(kind).offers(MergeSide::Incoming), block(kind).offers(MergeSide::Current)));

    // Assert
    assert_eq!(offered, [(true, true), (true, false), (false, true), (true, false)]);
}
