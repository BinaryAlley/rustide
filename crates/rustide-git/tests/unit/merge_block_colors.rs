//! Unit tests for [`MergeBlockColors`].

use rustide_editor_view::HatchSlant;
use rustide_text::{LineIndex, MergeBlock, MergeBlockKind, MergeSide};
use rustide_theme::{Theme, ThemeColors};

use super::MergeBlockColors;
use crate::{SegmentState, TakenSides, merge_part::MergePart};

/// Returns a block of `kind` with one line on each side.
fn block(kind: MergeBlockKind) -> MergeBlock {
    let lines = LineIndex::new(1)..LineIndex::new(2);
    MergeBlock { kind, common: lines.clone(), incoming: lines.clone(), current: lines, has_deleted_side: false }
}

/// Returns what is known of a block that is decided, with `taken` taken.
const fn decided(taken: TakenSides) -> SegmentState {
    SegmentState { taken, is_open: false, is_edited: false, untouched: None }
}

/// Returns the colors of the theme.
fn colors() -> ThemeColors {
    Theme::dark().colors
}

/// Covers MERGEEDITOR-023 and MERGEEDITOR-026: an open conflict is red in all three texts, and its thin lines run differently in each.
#[test]
fn new_when_a_conflict_is_open_should_be_red_everywhere() {
    // Arrange
    let theme = colors();
    let state = SegmentState { is_open: true, ..decided(TakenSides::Nothing) };

    // Act
    let [incoming, result, current] = MergePart::ALL.map(|part| MergeBlockColors::new(part, &block(MergeBlockKind::Conflict), state, &theme));

    // Assert
    assert_eq!((incoming.fill, incoming.word), (Some(theme.merge_open_line), Some(theme.merge_open_word)));
    assert_eq!((current.fill, current.word), (Some(theme.merge_open_line), Some(theme.merge_open_word)));
    assert_eq!((result.fill, result.word), (Some(theme.merge_open_result), None), "no words are marked in the result");
    let slants = [HatchSlant::Falling, HatchSlant::Crossed, HatchSlant::Rising];
    assert_eq!([incoming.hatch, result.hatch, current.hatch], slants.map(|slant| (theme.merge_open_hatch, slant)));
}

/// Covers MERGEEDITOR-023 and MERGEEDITOR-026: the side that is taken is green, and the other one is dimmed without a fill.
#[test]
fn new_when_one_side_is_taken_should_dim_the_other() {
    // Arrange
    let theme = colors();
    let state = decided(TakenSides::One(MergeSide::Current));

    // Act
    let [incoming, result, current] = MergePart::ALL.map(|part| MergeBlockColors::new(part, &block(MergeBlockKind::Conflict), state, &theme));

    // Assert
    assert_eq!((incoming.fill, incoming.text, incoming.word), (None, Some(theme.merge_left_out_text), Some(theme.merge_left_out_word)));
    assert_eq!((current.fill, current.text, current.word), (Some(theme.merge_taken_line), None, Some(theme.merge_taken_word)));
    assert_eq!(result.fill, Some(theme.merge_taken_line));
    assert_eq!(incoming.hatch.0, theme.merge_decided_hatch);
    assert_eq!((result.hatch, current.hatch), ((theme.merge_taken_hatch, HatchSlant::Rising), (theme.merge_taken_hatch, HatchSlant::Rising)));
}

/// Covers MERGEEDITOR-023 and MERGEEDITOR-033: a decided conflict without a side has both dimmed, and the common text is green.
#[test]
fn new_when_no_side_is_taken_should_dim_both() {
    // Arrange
    let theme = colors();

    // Act
    let [incoming, result, current] =
        MergePart::ALL.map(|part| MergeBlockColors::new(part, &block(MergeBlockKind::Conflict), decided(TakenSides::Nothing), &theme));

    // Assert
    assert_eq!([incoming.fill, current.fill], [None, None]);
    assert_eq!([incoming.text, current.text], [Some(theme.merge_left_out_text); 2]);
    assert_eq!((result.fill, result.hatch), (Some(theme.merge_taken_line), (theme.merge_decided_hatch, HatchSlant::Crossed)));
}

/// Covers MERGEEDITOR-023: a difference that was merged by itself marks only the side it came from, and one that is equal on both sides marks both.
#[test]
fn new_when_a_block_was_merged_by_itself_should_mark_the_side_it_came_from() {
    // Arrange
    let theme = colors();
    let of_current = decided(TakenSides::One(MergeSide::Current));
    let of_both = decided(TakenSides::One(MergeSide::Incoming));

    // Act
    let [unchanged, _, changed] = MergePart::ALL.map(|part| MergeBlockColors::new(part, &block(MergeBlockKind::Current), of_current, &theme));
    let [equal_incoming, _, equal_current] = MergePart::ALL.map(|part| MergeBlockColors::new(part, &block(MergeBlockKind::Both), of_both, &theme));

    // Assert
    assert_eq!((unchanged.fill, unchanged.text, unchanged.word), (None, None, None), "no mark at all");
    assert_eq!(changed.fill, Some(theme.merge_taken_line));
    assert_eq!((equal_incoming.fill, equal_current.fill), (Some(theme.merge_taken_line), Some(theme.merge_equal_line)));
}

/// Covers MERGEEDITOR-042: lines written by hand are green in the result, and gray thin lines stand beside them.
#[test]
fn of_written_lines_when_asked_should_fill_only_the_result() {
    // Arrange
    let theme = colors();

    // Act
    let found = MergePart::ALL.map(|part| MergeBlockColors::of_written_lines(part, &theme));

    // Assert
    assert_eq!(found.map(|colors| colors.fill), [None, Some(theme.merge_taken_line), None]);
    assert!(found.iter().all(|colors| colors.hatch.0 == theme.merge_decided_hatch));
}
