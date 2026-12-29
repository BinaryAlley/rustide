//! Unit tests for [`MergeResult`], with the text in the model of an editor, as the merge editor has it.

use std::sync::{Arc, atomic::AtomicBool};

use proptest::prelude::*;
use rustide_editor::{EditorModel, EditorSettings, StepId};
use rustide_text::{ByteOffset, LineEnding, LineMerge, MergeBlockKind, MergeSide, TextEdit, TextSnapshot, TextVersion};

use crate::{BlockChoice, BlockDirection, HeadingBox, MergeResult, ResultPlace, TakenSides};

/// A result with the editor that has its text.
struct Merging {
    /// What is decided.
    result: MergeResult,
    /// The text.
    model: EditorModel,
}

impl Merging {
    /// Starts a merge of two versions of `common`, or of two that started from nothing.
    fn new(common: Option<&str>, incoming: &str, current: &str) -> Self {
        let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
        let common = common.map(snapshot);
        let merge = LineMerge::try_new(common.as_ref(), &snapshot(incoming), &snapshot(current), &AtomicBool::new(false)).expect("nobody stops the merge");
        let (result, text) = MergeResult::new(Arc::new(merge));
        Self { result, model: EditorModel::new(&text, LineEnding::LineFeed, EditorSettings::default()) }
    }

    /// Returns two conflicts, with a change of the incoming side between them.
    fn of_three_blocks() -> Self {
        Self::new(Some("a\nb\nc\nd\ne\nf\ng\n"), "a\nB1\nc\nD\ne\nF1\ng\n", "a\nB2\nc\nd\ne\nF2\ng\n")
    }

    /// Returns the text.
    fn text(&self) -> String {
        self.model.snapshot().to_text()
    }

    /// Returns the text of the block `index`.
    fn block_text(&self, index: usize) -> String {
        let range = self.result.range(index);
        self.text().get(range.start.get()..range.end.get()).expect("the block is in the text").to_owned()
    }

    /// Clicks the box of `side` at the block `index`.
    fn click(&mut self, index: usize, side: MergeSide) {
        let click = self.result.plan_toggle(index, side).expect("the block has the box");
        let step = self.model.change_text(click.edits.clone(), "Click").expect("the edits fit the text");
        self.result.note_click(click, step);
    }

    /// Clicks the box in the heading of `side`.
    fn click_all(&mut self, side: MergeSide) {
        let click = self.result.plan_all(side).expect("there are conflicts");
        let step = self.model.change_text(click.edits.clone(), "Click").expect("the edits fit the text");
        self.result.note_click(click, step);
    }

    /// Replaces `range` with `text`, as somebody who writes there.
    fn write(&mut self, start: usize, end: usize, text: &str) {
        let edits = vec![TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)];
        let step: Option<StepId> = self.model.change_text(edits.clone(), "Typing").expect("the edit fits the text");
        self.result.note_edits(&edits, step, "Typing".into());
    }

    /// Undoes the newest `count` steps.
    fn undo(&mut self, count: usize) -> Option<usize> {
        let found = self.result.steps_to_undo(count);
        assert!(found.is_some(), "there are so many steps");
        let steps = found?;
        assert!(self.model.undo_steps(steps.text_count).is_ok(), "the text goes back");
        self.result.note_undone(steps.count)
    }

    /// Redoes the `count` steps undone last.
    fn redo(&mut self, count: usize) -> Option<usize> {
        let found = self.result.steps_to_redo(count);
        assert!(found.is_some(), "there are so many steps");
        let steps = found?;
        assert!(self.model.redo_steps(steps.text_count).is_ok(), "the text goes forward");
        self.result.note_redone(steps.count)
    }
}

/// Covers MERGEEDITOR-013.
#[test]
fn new_when_sides_differ_should_have_the_common_text_in_conflicts_and_the_changed_one_elsewhere() {
    // Act
    let merging = Merging::of_three_blocks();

    // Assert
    assert_eq!(merging.text(), "a\nb\nc\nD\ne\nf\ng\n");
    assert_eq!((merging.result.conflict_count(), merging.result.open_count()), (2, 2));
    assert_eq!(merging.result.count_of(MergeBlockKind::Incoming), 1);
    assert_eq!(merging.result.state(1).map(|state| (state.taken, state.is_open)), Some((TakenSides::One(MergeSide::Incoming), false)));
    assert_eq!(merging.result.state(3), None);
}

/// Covers MERGEEDITOR-003, MERGEEDITOR-031.
#[test]
fn new_when_there_is_no_common_text_should_leave_the_differences_out() {
    // Act
    let mut merging = Merging::new(None, "a\nx\nb\n", "a\ny\nb\n");

    // Assert
    assert_eq!(merging.text(), "a\nb\n");
    merging.click(0, MergeSide::Current);
    assert_eq!(merging.text(), "a\ny\nb\n");
}

/// Covers MERGEEDITOR-031, MERGEEDITOR-032, MERGEEDITOR-033, MERGEEDITOR-052.
#[test]
fn plan_toggle_when_both_boxes_are_clicked_should_put_the_second_side_below_the_first() {
    // Arrange
    let mut merging = Merging::of_three_blocks();

    // Act
    merging.click(0, MergeSide::Current);
    merging.click(0, MergeSide::Incoming);

    // Assert
    assert_eq!(merging.text(), "a\nB2\nB1\nc\nD\ne\nf\ng\n");
    assert_eq!(merging.result.open_count(), 1);
    merging.click(0, MergeSide::Current);
    assert_eq!(merging.block_text(0), "B1\n");
    merging.click(0, MergeSide::Incoming);
    assert_eq!(merging.block_text(0), "b\n");
    assert_eq!(merging.result.open_count(), 1, "a conflict decided for the common text is no longer open");
}

#[test]
fn plan_toggle_when_the_side_did_not_change_the_block_or_there_is_none_should_fail() {
    // Arrange
    let merging = Merging::of_three_blocks();
    for (case, index, side) in [("no box", 1, MergeSide::Current), ("no block", 3, MergeSide::Incoming), ("far beyond", usize::MAX, MergeSide::Incoming)] {
        // Act
        let planned = merging.result.plan_toggle(index, side);

        // Assert
        assert!(planned.is_err(), "case: {case}");
    }
}

/// Covers MERGEEDITOR-071.
#[test]
fn plan_toggle_when_the_upper_side_has_no_line_ending_at_the_end_should_add_one_between_the_sides() {
    // Arrange
    let mut merging = Merging::new(Some("a\r\nb"), "a\r\nX", "a\r\nY");

    // Act
    merging.click(0, MergeSide::Incoming);
    merging.click(0, MergeSide::Current);

    // Assert
    assert_eq!(merging.text(), "a\r\nX\r\nY");
}

/// Covers MERGEEDITOR-037.
#[test]
fn plan_all_when_clicked_twice_should_take_all_conflicts_and_leave_them_out_again() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    merging.click(2, MergeSide::Incoming);
    assert_eq!(merging.result.heading(MergeSide::Incoming), HeadingBox::Partial);

    // Act
    merging.click_all(MergeSide::Incoming);

    // Assert
    assert_eq!(merging.text(), "a\nB1\nc\nD\ne\nF1\ng\n");
    assert_eq!((merging.result.heading(MergeSide::Incoming), merging.result.heading(MergeSide::Current)), (HeadingBox::Ticked, HeadingBox::Empty));
    assert_eq!(merging.result.open_count(), 0);
    merging.click_all(MergeSide::Incoming);
    assert_eq!(merging.text(), "a\nb\nc\nD\ne\nf\ng\n");
    assert_eq!(merging.undo(1), Some(0));
    assert_eq!(merging.text(), "a\nB1\nc\nD\ne\nF1\ng\n", "all of it is one step");
}

#[test]
fn plan_all_when_there_are_no_conflicts_should_fail() {
    // Arrange
    let merging = Merging::new(Some("a\nb\n"), "a\nB\n", "a\nb\n");

    // Act
    let planned = merging.result.plan_all(MergeSide::Incoming);

    // Assert
    assert_eq!(planned.map(|click| click.first_block()), Err("There are no conflicts.".to_owned()));
}

/// Covers MERGEEDITOR-040, MERGEEDITOR-041.
#[test]
fn note_edits_when_somebody_writes_in_an_open_conflict_should_decide_it_until_a_click_replaces_the_text() {
    // Arrange
    let mut merging = Merging::of_three_blocks();

    // Act
    merging.write(3, 3, "own");

    // Assert
    let state = merging.result.state(0).expect("there is a first block");
    assert_eq!((state.is_open, state.is_edited, state.taken), (false, true, TakenSides::Nothing));
    assert_eq!(merging.block_text(0), "bown\n");
    merging.click(0, MergeSide::Incoming);
    assert_eq!(merging.block_text(0), "B1\n");
    assert_eq!(merging.result.state(0).map(|after| after.is_edited), Some(false));
}

/// Covers MERGEEDITOR-042.
#[test]
fn note_edits_when_somebody_writes_in_unchanged_lines_should_leave_the_blocks_as_they_are() {
    // Arrange
    let mut merging = Merging::of_three_blocks();

    // Act
    merging.write(0, 1, "longer");

    // Assert
    assert!(merging.result.has_edit_above(0));
    assert!(!merging.result.has_edit_above(1));
    assert_eq!(merging.result.open_count(), 2);
    assert_eq!((merging.block_text(0), merging.block_text(2)), ("b\n".to_owned(), "f\n".to_owned()));
}

#[test]
fn note_edits_when_a_range_over_blocks_is_replaced_should_keep_the_lengths_with_the_text() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    let end = merging.text().len();

    // Act
    merging.write(3, end - 3, "own");

    // Assert
    assert_eq!(merging.text(), "a\nbown\ng\n");
    assert_eq!(merging.block_text(0), "bown");
    assert_eq!((merging.block_text(1), merging.block_text(2)), (String::new(), "\n".to_owned()));
    assert_eq!(merging.undo(1), Some(0));
    assert_eq!((merging.block_text(1), merging.block_text(2)), ("D\n".to_owned(), "f\n".to_owned()));
}

/// Covers MERGEEDITOR-043.
#[test]
fn note_undone_when_clicks_and_typing_alternate_should_take_them_back_in_turn() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    merging.click(0, MergeSide::Incoming);
    merging.write(4, 4, "own");
    merging.click(2, MergeSide::Current);
    let last = merging.text();

    // Act
    let shown = merging.undo(2);

    // Assert
    assert_eq!(shown, Some(0));
    assert_eq!(merging.text(), "a\nB1\nc\nD\ne\nf\ng\n");
    assert_eq!((merging.result.undo_count(), merging.result.redo_count()), (1, 2));
    assert_eq!(merging.result.state(0).map(|state| state.is_edited), Some(false));
    assert_eq!(merging.redo(2), Some(2));
    assert_eq!(merging.text(), last);
    assert_eq!(merging.result.open_count(), 0);
}

/// Covers MERGEEDITOR-043.
#[test]
fn note_undone_when_a_click_changed_no_text_should_still_take_its_decision_back() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    merging.click(0, MergeSide::Incoming);
    merging.click(0, MergeSide::Incoming);
    let click = merging.result.plan_toggle(0, MergeSide::Current).expect("the block has the box");
    merging.result.note_click(click, None);

    // Act
    let steps = merging.result.steps_to_undo(1);

    // Assert
    assert_eq!(steps.map(|steps| (steps.count, steps.text_count)), Some((1, 0)));
    assert_eq!(merging.result.note_undone(1), Some(0));
    assert_eq!(merging.result.state(0).map(|state| state.taken), Some(TakenSides::Nothing));
    assert_eq!(merging.result.steps_to_undo(3), None);
}

/// Covers MERGEEDITOR-050.
#[test]
fn neighbor_when_going_through_blocks_should_stop_at_the_first_and_the_last() {
    let merging = Merging::of_three_blocks();
    let cases = [
        ("from the top", ResultPlace::AboveBlock(0), BlockDirection::Next, BlockChoice::Every, Some(0)),
        ("to the next", ResultPlace::InBlock(0), BlockDirection::Next, BlockChoice::Every, Some(1)),
        ("to the next conflict", ResultPlace::InBlock(0), BlockDirection::Next, BlockChoice::Conflicts, Some(2)),
        ("beyond the last", ResultPlace::InBlock(2), BlockDirection::Next, BlockChoice::Every, None),
        ("from the bottom", ResultPlace::AboveBlock(3), BlockDirection::Previous, BlockChoice::Every, Some(2)),
        ("to the conflict before", ResultPlace::InBlock(2), BlockDirection::Previous, BlockChoice::Conflicts, Some(0)),
        ("before the first", ResultPlace::InBlock(0), BlockDirection::Previous, BlockChoice::Every, None),
    ];
    for (case, place, direction, choice, expected) in cases {
        // Act
        let found = merging.result.neighbor(place, direction, choice);

        // Assert
        assert_eq!(found, expected, "case: {case}");
    }
}

#[test]
fn place_at_when_the_offset_is_in_a_block_or_above_one_should_tell_which() {
    // Arrange
    let merging = Merging::of_three_blocks();

    // Act
    let places = [0, 2, 4].map(|offset| merging.result.place_at(ByteOffset::new(offset)));

    // Assert
    assert_eq!(places, [ResultPlace::AboveBlock(0), ResultPlace::InBlock(0), ResultPlace::AboveBlock(1)]);
}

/// Covers MERGEEDITOR-042: what is written between two blocks is known from its first to its last byte, and until it is undone.
#[test]
fn edited_above_when_somebody_writes_between_blocks_should_return_what_was_written() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    let before = merging.result.edited_above(1);

    // Act
    merging.write(5, 5, "xy");
    let written = [0, 1, 2, 3].map(|index| merging.result.edited_above(index));
    merging.undo(1);

    // Assert
    assert_eq!(before, None);
    assert_eq!(written, [None, Some(ByteOffset::new(5)..ByteOffset::new(7)), None, None]);
    assert_eq!(merging.result.edited_above(1), None);
}

/// Covers MERGEEDITOR-026: the lines of a block follow what is taken, and the number of the layout changes with them.
#[test]
fn lines_when_both_sides_are_taken_should_have_a_line_more() {
    // Arrange
    let mut merging = Merging::of_three_blocks();
    let lines = |known: &Merging| [0, 1].map(|index| known.result.lines(index, &known.model.snapshot())).map(|lines| (lines.start.get(), lines.end.get()));
    let (before, version) = (lines(&merging), merging.result.layout_version());

    // Act
    merging.click(0, MergeSide::Incoming);
    merging.click(0, MergeSide::Current);

    // Assert
    assert_eq!(before, [(1, 2), (3, 4)]);
    assert_eq!(lines(&merging), [(1, 3), (4, 5)]);
    assert_ne!(merging.result.layout_version(), version);
}

proptest! {
    /// Covers MERGEEDITOR-043, MERGEEDITOR-075: whatever is clicked and written, the blocks stay where their text is, and undoing all of it gives the start back.
    #[test]
    fn note_undone_when_anything_was_done_should_give_the_start_back(
        steps in prop::collection::vec((0_usize..3, any::<bool>(), 0_usize..40, 0_usize..6), 1..12),
    ) {
        // Arrange
        let mut merging = Merging::of_three_blocks();
        let start = merging.text();
        for (index, is_click, from, length) in steps {
            if is_click {
                merging.click(index, MergeSide::Incoming);
            } else {
                let end = merging.text().len();
                merging.write(from.min(end), from.saturating_add(length).min(end), "xy");
            }
            let covered: usize = (0..3).map(|block| merging.block_text(block).len()).sum();
            prop_assert!(covered <= merging.text().len());
        }
        let all = merging.result.undo_count();

        // Act
        merging.undo(all);

        // Assert
        prop_assert_eq!(merging.text(), start);
        prop_assert_eq!((merging.block_text(0), merging.block_text(1), merging.block_text(2)), ("b\n".to_owned(), "D\n".to_owned(), "f\n".to_owned()));
        prop_assert_eq!(merging.result.open_count(), 2);
    }
}
