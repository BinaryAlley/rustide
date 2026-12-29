//! Unit tests for [`TakenSides`].

use rustide_text::{LineIndex, MergeBlock, MergeBlockKind, MergeSide};

use crate::TakenSides;

/// Returns a conflict, of which one side has no lines when `has_deleted_side`.
fn conflict(has_deleted_side: bool) -> MergeBlock {
    let lines = LineIndex::new(1)..LineIndex::new(2);
    MergeBlock { kind: MergeBlockKind::Conflict, common: lines.clone(), incoming: lines.clone(), current: lines, has_deleted_side }
}

/// Covers MERGEEDITOR-031, MERGEEDITOR-032, MERGEEDITOR-033.
#[test]
fn toggled_when_boxes_are_clicked_should_take_in_the_order_of_the_clicks() {
    let (incoming, current) = (MergeSide::Incoming, MergeSide::Current);
    let cases = [
        ("the first box", TakenSides::Nothing, incoming, TakenSides::One(incoming)),
        ("the same box again", TakenSides::One(incoming), incoming, TakenSides::Nothing),
        ("the other box", TakenSides::One(incoming), current, TakenSides::BothFrom(incoming)),
        ("the other box, from below", TakenSides::One(current), incoming, TakenSides::BothFrom(current)),
        ("the upper of both", TakenSides::BothFrom(incoming), incoming, TakenSides::One(current)),
        ("the lower of both", TakenSides::BothFrom(incoming), current, TakenSides::One(incoming)),
    ];
    for (case, before, side, expected) in cases {
        // Act
        let after = before.toggled(side, &conflict(false));

        // Assert
        assert_eq!(after, expected, "case: {case}");
    }
}

/// Covers MERGEEDITOR-034.
#[test]
fn toggled_when_a_side_deleted_the_lines_should_take_one_side_instead_of_the_other() {
    // Act
    let after = TakenSides::One(MergeSide::Incoming).toggled(MergeSide::Current, &conflict(true));

    // Assert
    assert_eq!(after, TakenSides::One(MergeSide::Current));
}

#[test]
fn has_when_sides_are_taken_should_agree_with_their_order() {
    let every = [TakenSides::Nothing, TakenSides::One(MergeSide::Incoming), TakenSides::One(MergeSide::Current), TakenSides::BothFrom(MergeSide::Current)];
    for taken in every {
        for side in [MergeSide::Incoming, MergeSide::Current] {
            // Act
            let is_taken = taken.has(side);

            // Assert
            assert_eq!(is_taken, taken.in_order().contains(&side), "case: {taken:?}, {side:?}");
        }
    }
    assert_eq!(TakenSides::BothFrom(MergeSide::Current).in_order(), [MergeSide::Current, MergeSide::Incoming]);
}
