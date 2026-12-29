//! Unit tests for [`MergeRows`].

use std::{
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_text::{ByteOffset, LineIndex, LineMerge, MergeSide, TextEdit, TextSnapshot, TextVersion};

use super::MergeRows;
use crate::{MergeResult, merge_part::MergePart};

/// The common version of the tests.
const COMMON: &str = "a\nb\nc\nd\ne\n";

/// The incoming version: three lines in place of the second one.
const INCOMING: &str = "a\nI1\nI2\nI3\nc\nd\ne\n";

/// The current version: two lines in its place.
const CURRENT: &str = "a\nC1\nC2\nc\nd\ne\n";

/// A result with its text.
struct Laid {
    /// What is decided.
    result: MergeResult,
    /// The text.
    text: String,
}

impl Laid {
    /// Starts the merge of `incoming` and `current`, which came from [`COMMON`].
    fn new(incoming: &str, current: &str) -> Self {
        let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
        let merge = LineMerge::try_new(Some(&snapshot(COMMON)), &snapshot(incoming), &snapshot(current), &AtomicBool::new(false));
        let (result, text) = MergeResult::new(Arc::new(merge.expect("nobody stops the merge")));
        Self { result, text }
    }

    /// Clicks the box of `side` at the first block.
    fn click(&mut self, side: MergeSide) {
        let click = self.result.plan_toggle(0, side).expect("the block has the box");
        for edit in click.edits().iter().rev() {
            self.text.replace_range(edit.range.start.get()..edit.range.end.get(), &edit.text);
        }
        self.result.note_click(click, None);
    }

    /// Writes `text` in place of `range`.
    fn write(&mut self, range: Range<usize>, text: &str) {
        self.text.replace_range(range.clone(), text);
        let edits = [TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), text)];
        self.result.note_edits(&edits, None, "Typing".into());
    }

    /// Returns the rows.
    fn rows(&self) -> MergeRows {
        MergeRows::new(&self.result, &TextSnapshot::new(&self.text, TextVersion::default()))
    }
}

/// Returns the lines of the first block in each text, with the room above and below them.
fn first_block(rows: &MergeRows) -> [(Range<usize>, usize, usize); 3] {
    MergePart::ALL.map(|part| {
        let (_, placed) = rows.blocks_in(part, &(LineIndex::new(0)..LineIndex::new(100))).next().expect("there is a block");
        (placed.lines.start.get()..placed.lines.end.get(), placed.above, placed.below)
    })
}

/// Returns how many rows each text has with its room.
fn heights(laid: &Laid, rows: &MergeRows) -> [usize; 3] {
    let end = LineIndex::new(1_000);
    let lines = |text: &str| TextSnapshot::new(text, TextVersion::default()).line_count();
    let [incoming, current] = [MergeSide::Incoming, MergeSide::Current].map(|side| laid.result.merge().text(side).line_count());
    [
        incoming + rows.rooms(MergePart::Incoming).rows_above(end),
        lines(&laid.text) + rows.rooms(MergePart::Result).rows_above(end),
        current + rows.rooms(MergePart::Current).rows_above(end),
    ]
}

/// Covers MERGEEDITOR-026.
#[test]
fn new_when_a_conflict_is_open_should_have_the_room_above_the_lines() {
    // Arrange
    let laid = Laid::new(INCOMING, CURRENT);

    // Act
    let rows = laid.rows();

    // Assert
    assert_eq!(first_block(&rows), [(1..4, 0, 0), (1..2, 2, 0), (1..3, 1, 0)]);
    assert_eq!(heights(&laid, &rows), [8, 8, 8], "MERGEEDITOR-054: the texts are equally high");
}

/// Covers MERGEEDITOR-026: the room shows in which order both sides were taken.
#[test]
fn new_when_both_sides_are_taken_should_put_each_beside_its_lines_in_the_result() {
    // Arrange
    let mut laid = Laid::new(INCOMING, CURRENT);
    laid.click(MergeSide::Current);
    laid.click(MergeSide::Incoming);

    // Act
    let rows = laid.rows();

    // Assert
    assert_eq!(first_block(&rows), [(1..4, 2, 0), (1..6, 0, 0), (1..3, 0, 3)]);
    assert_eq!(heights(&laid, &rows), [10, 10, 10]);
}

/// Covers MERGEEDITOR-026 and MERGEEDITOR-034: a side without lines has only room.
#[test]
fn new_when_a_side_deleted_the_lines_should_have_only_room_there() {
    // Arrange
    let mut laid = Laid::new("a\nc\nd\ne\n", CURRENT);
    laid.click(MergeSide::Incoming);

    // Act
    let rows = laid.rows();

    // Assert
    assert_eq!(first_block(&rows), [(1..1, 2, 0), (1..1, 2, 0), (1..3, 0, 0)]);
    assert_eq!(heights(&laid, &rows), [7, 7, 7]);
}

/// Covers MERGEEDITOR-042: new lines outside of every block have room beside them in both upper texts.
#[test]
fn new_when_lines_are_written_outside_a_block_should_have_room_beside_them() {
    // Arrange
    let after_c = "a\nb\nc".len();
    let cases = [(after_c..after_c, "\nnew\nmore"), (after_c + 1..after_c + 1, "new\nmore\n")];

    for (range, written) in cases {
        let mut laid = Laid::new(INCOMING, CURRENT);
        laid.write(range, written);

        // Act
        let rows = laid.rows();

        // Assert
        let all = LineIndex::new(0)..LineIndex::new(100);
        let found = MergePart::ALL.map(|part| {
            let placed = rows.written_in(part, &all).next().expect("something was written");
            (placed.lines.start.get()..placed.lines.end.get(), placed.below)
        });
        assert_eq!(found, [(5..5, 2), (3..5, 0), (4..4, 2)], "{written:?}");
        assert_eq!(heights(&laid, &rows), [10, 10, 10], "{written:?}");
    }
}

/// Covers MERGEEDITOR-042: a line that is only changed needs no room, and a removed one leaves some in the result.
#[test]
fn new_when_an_unchanged_line_is_changed_or_removed_should_stay_level() {
    // Arrange
    let line_d = "a\nb\nc\n".len();
    let mut changed = Laid::new(INCOMING, CURRENT);
    changed.write(line_d..line_d + 1, "D!");
    let mut removed = Laid::new(INCOMING, CURRENT);
    removed.write(line_d..line_d + 2, "");

    // Act
    let (of_changed, of_removed) = (changed.rows(), removed.rows());

    // Assert
    let all = LineIndex::new(0)..LineIndex::new(100);
    let in_result = |rows: &MergeRows| rows.written_in(MergePart::Result, &all).next().map(|placed| (placed.lines.clone(), placed.below));
    assert_eq!(in_result(&of_changed), Some((LineIndex::new(3)..LineIndex::new(4), 0)));
    assert_eq!(in_result(&of_removed), Some((LineIndex::new(3)..LineIndex::new(3), 1)));
    assert_eq!(heights(&changed, &of_changed), [8, 8, 8]);
    assert_eq!(heights(&removed, &of_removed), [8, 8, 8]);
}

/// Covers MERGEEDITOR-075: only what is among the lines in view is returned.
#[test]
fn blocks_in_when_there_are_thousands_should_return_those_in_view() {
    // Arrange
    let text = |mark: &str| (0..5_000).flat_map(|number| [format!("{mark}{number}\n"), format!("same {number}\n")]).collect::<String>();
    let snapshot = |content: &str| TextSnapshot::new(content, TextVersion::default());
    let merge = LineMerge::try_new(Some(&snapshot(&text("b"))), &snapshot(&text("i")), &snapshot(&text("c")), &AtomicBool::new(false));
    let (result, merged) = MergeResult::new(Arc::new(merge.expect("nobody stops the merge")));
    let rows = MergeRows::new(&result, &snapshot(&merged));

    // Act
    let found: Vec<usize> = rows.blocks_in(MergePart::Current, &(LineIndex::new(4_001)..LineIndex::new(4_005))).map(|(index, _)| index).collect();

    // Assert
    assert_eq!(result.merge().blocks().len(), 5_000);
    assert_eq!(found, [2_000, 2_001, 2_002]);
}
