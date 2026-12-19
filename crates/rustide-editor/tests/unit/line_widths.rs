//! Unit tests for [`LineWidths`].

use proptest::prelude::*;
use rustide_text::{ByteOffset, LineIndex, TextBuffer, TextEdit};

use crate::{
    DisplayMap, LineWidths,
    line_widths::{MAXIMUM_BLOCK_LENGTH, WidthChange},
};

/// How many columns a tab goes to the next multiple of in these tests.
const TAB_SIZE: usize = 4;

/// The bytes of a text from one offset to another, and what comes in their place.
type Replaced<'text> = (usize, usize, &'text str);

/// Returns the columns of every line in `widths`, after checking that no block is empty or too long and that each knows its widest line.
fn lines_of(widths: &LineWidths) -> Vec<u32> {
    for block in &widths.blocks {
        assert!((1..=MAXIMUM_BLOCK_LENGTH).contains(&block.widths.len()), "a block of {} lines", block.widths.len());
        assert_eq!(Some(block.widest), block.widths.iter().copied().max());
    }
    widths.blocks.iter().flat_map(|block| block.widths.iter().copied()).collect()
}

/// Replaces the bytes from `start` to `end` of the text in `buffer` by `text`, for each of `edits`, and lets `widths` follow.
fn edit(buffer: &mut TextBuffer, widths: &mut LineWidths, edits: &[Replaced<'_>]) {
    let edits: Vec<TextEdit> =
        edits.iter().map(|(start, end, text)| TextEdit { range: ByteOffset::new(*start)..ByteOffset::new(*end), text: (*text).to_owned() }).collect();
    let before = buffer.snapshot();
    let after = buffer.apply(&edits).expect("the edits are in order and inside the text");
    widths.apply(&WidthChange::of_edits(&edits, &before, &after, TAB_SIZE));
}

#[test]
fn apply_when_lines_come_and_go_in_many_blocks_should_give_what_measuring_again_gives() {
    let line = "int count;\n".len();
    let many = "a\n".repeat(2_000);
    let cases: [(&str, Vec<Replaced<'_>>); 6] = [
        ("a line in the middle of a full block", vec![(100 * line, 100 * line, "wider than before\n")]),
        ("many lines at once", vec![(700 * line, 700 * line, &many)]),
        ("lines of several blocks go", vec![(300 * line + 2, 2_600 * line + 3, "")]),
        (
            "several edits, some in one line",
            vec![(1, 2, "\t"), (4, 4, "xyz"), (5 * line, 6 * line, ""), (1_500 * line, 1_500 * line, "\n\n"), (2_999 * line, 3_000 * line, "end")],
        ),
        ("the last line", vec![(3_000 * line, 3_000 * line, "wide\twide")]),
        ("everything", vec![(0, 3_000 * line, "")]),
    ];
    for (case, edits) in cases {
        // Arrange
        let mut buffer = TextBuffer::new(&"int count;\n".repeat(3_000));
        let mut widths = LineWidths::measured(&buffer.snapshot(), TAB_SIZE);

        // Act
        edit(&mut buffer, &mut widths, &edits);

        // Assert
        assert_eq!(lines_of(&widths), lines_of(&LineWidths::measured(&buffer.snapshot(), TAB_SIZE)), "{case}");
    }
}

#[test]
fn apply_when_lines_are_added_one_by_one_should_keep_the_blocks_filled() {
    // Arrange
    let mut buffer = TextBuffer::new(&"a\n".repeat(512));
    let mut widths = LineWidths::measured(&buffer.snapshot(), TAB_SIZE);

    // Act
    for _ in 0..1_000 {
        edit(&mut buffer, &mut widths, &[(200, 200, "\n")]);
    }

    // Assert
    assert_eq!(lines_of(&widths).len(), 1_513);
    assert!(widths.blocks.len() < 16, "{} blocks for 1,513 lines", widths.blocks.len());
}

#[test]
fn measured_at_start_when_the_text_is_longer_should_count_the_lines_after_it_as_empty() {
    // Arrange
    let snapshot = TextBuffer::new("one\nthree\nfour\n").snapshot();

    // Act
    let widths = [0, 6, 100].map(|count| lines_of(&LineWidths::measured_at_start(&snapshot, count, TAB_SIZE)));

    // Assert
    assert_eq!(widths, [vec![0, 0, 0, 0], vec![3, 2, 0, 0], vec![3, 5, 4, 0]]);
}

#[test]
fn widest_shown_when_lines_are_hidden_should_leave_them_out_in_every_block() {
    // Arrange
    let lines: Vec<String> = (0..2_000).map(|line| "x".repeat(line % 700)).collect();
    let text = lines.join("\n") + "\n";
    let widths = LineWidths::measured(&TextBuffer::new(&text).snapshot(), TAB_SIZE);
    let cases: [(&[(usize, usize)], usize); 5] =
        [(&[], 699), (&[(699, 699), (1_399, 1_399)], 698), (&[(100, 1_999)], 99), (&[(0, 1_399)], 599), (&[(10, 20), (300, 1_450), (1_460, 1_999)], 299)];
    for (hidden, expected) in cases {
        let ranges = hidden.iter().map(|(first, last)| LineIndex::new(*first)..=LineIndex::new(*last));
        let display = DisplayMap::new(2_001, ranges);

        // Act
        let widest = widths.widest_shown(&display);

        // Assert
        assert_eq!(widest, expected, "without the lines {hidden:?}");
    }
}

proptest! {
    #[test]
    fn apply_when_line_breaks_are_taken_apart_and_completed_should_give_what_measuring_again_gives(
        text in "[ab\t\r\n]{0,30}",
        steps in prop::collection::vec((0_usize..31, 0_usize..6, "[ab\t\r\n]{0,4}", 0_usize..6, 0_usize..6, "[ab\r\n]{0,3}"), 1..6),
    ) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let mut widths = LineWidths::measured(&buffer.snapshot(), TAB_SIZE);

        for (start, removed, first, gap, removed_later, second) in &steps {
            // Act
            let length = buffer.snapshot().length().get();
            let start = (*start).min(length);
            let end = (start + removed).min(length);
            let later = (end + gap).min(length);
            edit(&mut buffer, &mut widths, &[(start, end, first.as_str()), (later, (later + removed_later).min(length), second.as_str())]);

            // Assert
            let snapshot = buffer.snapshot();
            let lines = lines_of(&widths);
            prop_assert_eq!(lines.len(), snapshot.line_count());
            prop_assert_eq!(lines, lines_of(&LineWidths::measured(&snapshot, TAB_SIZE)), "{:?}", snapshot.to_text());
        }
    }
}
