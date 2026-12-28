//! Unit tests for [`OutputText`].

use std::{
    iter,
    path::{Path, PathBuf},
};

use proptest::prelude::*;

use crate::{DocumentEdit, FilePlace, OutputEntry, OutputLimits, OutputLineKind, OutputMessage, OutputSnapshot, OutputText, Severity, SourcePosition};

/// The file the places are in.
const FILE: &str = "/shop/Customer.cs";

/// Tells `output` that `count` lines were inserted at the top of [`FILE`].
fn insert_lines(output: &OutputText, count: u32) {
    let start_of = |line: u32| SourcePosition { line: line + 1, column: Some(1) };
    output.map_through_edit(Path::new(FILE), &DocumentEdit::replacing(start_of(0)..start_of(0), start_of(count)));
}

/// Returns the line that `output` finds the code of line 5 of [`FILE`] in.
fn line_now(output: &OutputText) -> u32 {
    output.current_position(&FilePlace { path: PathBuf::from(FILE), line: 5, column: None }).line
}

/// Covers OUTPUT-052 and ERRORLIST-033: the tool read the file when its work began, which is when the output was emptied.
#[test]
fn current_position_when_the_output_was_emptied_should_follow_the_edits_since_then() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    insert_lines(&output, 10);
    output.clear();
    insert_lines(&output, 1);
    output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: None }]);
    insert_lines(&output, 2);

    // Act
    let line = line_now(&output);

    // Assert
    assert_eq!(line, 8);
}

/// Covers OUTPUT-052 and ERRORLIST-033: the edits of a document that was closed without saving are gone.
#[test]
fn forget_edits_when_called_should_put_places_back_to_where_they_were_reported() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    insert_lines(&output, 10);

    // Act
    output.forget_edits(Path::new(FILE));

    // Assert
    assert_eq!(line_now(&output), 5);
}

#[test]
fn clear_when_there_is_text_should_return_it() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    output.append(["one", "two"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));

    // Act
    let cleared = output.clear();

    // Assert
    assert_eq!((cleared.line_count(), output.snapshot().line_count()), (2, 0));
    assert!(format!("{output:?}").contains("line_count: 0"), "unexpected description: {output:?}");
}

/// Returns `count` plain entries.
fn plain_lines(count: usize) -> impl Iterator<Item = OutputEntry> {
    iter::repeat_n(OutputEntry { text: "a line".to_owned(), project_number: None, message: None }, count)
}

/// Covers OUTPUT-050: a message has its summary on each of its lines, and text without a message has none.
#[test]
fn append_with_summaries_when_a_message_has_one_should_keep_it_on_each_line() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    let message = Some(OutputMessage { severity: Severity::Warning, place: None });
    let entries = [
        (OutputEntry { text: "a.cs(1): careful\nplease".to_owned(), project_number: None, message: message.clone() }, Some("careful".to_owned())),
        (OutputEntry { text: "no summary".to_owned(), project_number: None, message }, None),
        (OutputEntry { text: "plain".to_owned(), project_number: None, message: None }, Some("belongs to nothing".to_owned())),
    ];

    // Act
    output.append_with_summaries(entries);

    // Assert
    let snapshot = output.snapshot();
    let lines: Vec<_> = (0..snapshot.line_count()).filter_map(|index| snapshot.line(index)).map(|line| (line.summary, line.kind)).collect();
    let kind = Some(OutputLineKind::Warning);
    assert_eq!(lines, [(Some("careful"), kind), (Some("careful"), kind), (None, kind), (None, None)]);
}

/// Covers OUTPUT-042: a line keeps its number while older ones are removed, and is found by it until it is removed itself.
#[test]
fn index_of_when_older_lines_were_removed_should_find_a_line_by_its_number() {
    // Arrange
    let output = OutputText::new(OutputLimits { maximum_line_count: 100, maximum_byte_count: usize::MAX });
    output.append(plain_lines(90));
    let before = output.snapshot();
    let number = before.number_of(80);

    // Act
    output.append(plain_lines(50));
    let after = output.snapshot();

    // Assert
    assert_eq!((number, before.index_of(80)), (80, Some(80)));
    let removed = after.removed_line_count();
    let found = after.index_of(number).expect("the line is still there");
    assert_eq!((found, after.number_of(found)), (81 - usize::try_from(removed).expect("the number is small"), number), "one line says that others are missing");
    assert_eq!((after.index_of(removed - 1), after.index_of(140)), (None, None), "the line was removed, or is still to come");
    assert_eq!((after.number_of(0), after.index_of(139)), (removed - 1, Some(after.line_count() - 1)));
}

/// Covers OUTPUT-023: lines from before and after the output was emptied can be told apart.
#[test]
fn clear_when_called_should_count_how_often_the_output_was_emptied() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    output.append(plain_lines(3));
    let counts = || (output.snapshot().emptied_count(), output.snapshot().line_count());
    let before = counts();

    // Act
    let cleared = output.clear();
    output.append(plain_lines(3));
    let after_one = counts();
    drop(output.clear());

    // Assert
    assert_eq!((before, cleared.emptied_count(), cleared.line_count()), ((0, 3), 0, 3));
    assert_eq!((after_one, counts()), ((1, 3), (2, 0)));
}

/// Returns `text` as a plain entry.
fn plain(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

/// Returns how many columns the widest line of `snapshot` has, by looking at each of them. A tab goes to the next multiple of four (OUTPUT-045).
fn widest_line(snapshot: &OutputSnapshot) -> usize {
    let columns = |text: &str| text.chars().fold(0, |column, character| if character == '\t' { (column / 4 + 1) * 4 } else { column + 1 });
    (0..snapshot.line_count()).filter_map(|index| snapshot.line(index)).map(|line| columns(line.text)).max().unwrap_or_default()
}

/// Covers OUTPUT-064 and OUTPUT-045: the widest line counts wherever it is, in columns.
#[test]
fn widest_columns_when_lines_were_written_should_be_those_of_the_widest() {
    let cases: [(&[&str], usize); 9] = [
        (&[], 0),
        (&[""], 0),
        (&["one", "three", "to"], 5),
        (&["one\r\nthree\rto\nfour"], 5),
        (&["\tab", "abcde"], 6),
        (&["a\tb", "abcd"], 5),
        (&["é𝄞x", "ab"], 3),
        (&["a\u{1}b", "ab"], 3),
        (&["\u{1b}[31mred\u{1b}[0m", "four"], 4),
    ];
    for (texts, expected) in cases {
        // Arrange
        let output = OutputText::new(OutputLimits::default());

        // Act
        output.append(texts.iter().copied().map(plain));

        // Assert
        assert_eq!(output.snapshot().widest_columns(), expected, "{texts:?}");
    }
}

/// Covers OUTPUT-064: the width grows with a wider line only, and falls when the output is emptied. A snapshot taken before keeps its own.
#[test]
fn widest_columns_when_more_is_written_and_all_is_cleared_should_follow_in_later_snapshots_only() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    let mut snapshots = vec![output.snapshot()];

    // Act
    for text in ["twelve chars", "short", "fourteen chars", "fourteen again"] {
        output.append([plain(text)]);
        snapshots.push(output.snapshot());
    }
    let cleared = output.clear();
    snapshots.push(output.snapshot());
    output.append([plain("short")]);
    snapshots.push(output.snapshot());

    // Assert
    let widths: Vec<_> = snapshots.iter().map(OutputSnapshot::widest_columns).collect();
    assert_eq!(widths, [0, 12, 12, 14, 14, 0, 5]);
    assert_eq!(cleared.widest_columns(), 14);
}

/// Covers OUTPUT-064 and OUTPUT-042: once the widest line was removed from the top, the widest one left counts.
#[test]
fn widest_columns_when_the_widest_line_is_removed_should_be_those_of_the_widest_left() {
    // Arrange
    let output = OutputText::new(OutputLimits { maximum_line_count: 100, maximum_byte_count: usize::MAX });
    output.append([plain(&"x".repeat(900))]);
    output.append(plain_lines(60));
    output.append([plain(&"y".repeat(700))]);
    let before = output.snapshot();

    // Act
    output.append(plain_lines(60));
    let after_one = output.snapshot();
    output.append(plain_lines(200));
    let after_both = output.snapshot();

    // Assert
    assert_eq!((before.widest_columns(), after_one.widest_columns()), (900, 700));
    assert!(after_both.widest_columns() < 700, "both are gone, and {} columns are left", after_both.widest_columns());
    assert_eq!(after_both.widest_columns(), widest_line(&after_both), "the line about the missing ones is a line as well");
}

proptest! {
    /// Covers OUTPUT-064: whatever is written, removed and cleared, the width is the one that looking at every line gives.
    #[test]
    fn widest_columns_when_lines_come_and_go_should_be_those_of_the_widest_there_is(
        batches in prop::collection::vec((prop::collection::vec((prop::option::of(1_u32..20), "([a-c\t]|\u{1b}\\[31m){0,120}"), 0..30), prop::bool::weighted(0.1)), 1..20),
        maximum_line_count in 1_usize..80,
        maximum_byte_count in 1_usize..4_000,
    ) {
        // Arrange
        let output = OutputText::new(OutputLimits { maximum_line_count, maximum_byte_count });

        for (texts, is_cleared) in batches {
            // Act
            if is_cleared {
                drop(output.clear());
            }
            output.append(texts.iter().map(|(project_number, text)| OutputEntry { project_number: *project_number, ..plain(text) }));

            // Assert
            let snapshot = output.snapshot();
            prop_assert_eq!(snapshot.widest_columns(), widest_line(&snapshot));
        }
    }
}

/// Returns the lines of `output`.
fn texts(output: &OutputText) -> Vec<String> {
    let lines = output.snapshot();
    (0..lines.line_count()).filter_map(|index| lines.line(index)).map(|line| line.text.to_owned()).collect()
}

/// Covers DEBUGRUN-006 and OUTPUT-045: text that comes in pieces has the same lines as in one piece, wherever it was cut, also between the two characters of a
/// line break.
#[test]
fn append_written_when_the_text_comes_in_pieces_should_have_the_same_lines() {
    let text = "one\r\ntwo\rthree\n\nfo\tur\r\n\r\nfive";
    for length in 1..=text.len() {
        // Arrange
        let (whole, in_pieces) = (OutputText::new(OutputLimits::default()), OutputText::new(OutputLimits::default()));
        whole.append([OutputEntry { text: text.to_owned(), project_number: None, message: None }]);

        // Act
        for piece in text.as_bytes().chunks(length) {
            in_pieces.append_written(&String::from_utf8_lossy(piece));
        }

        // Assert
        assert_eq!(texts(&in_pieces), texts(&whole), "pieces of {length}");
        assert_eq!(in_pieces.snapshot().widest_columns(), whole.snapshot().widest_columns(), "pieces of {length}");
        assert_eq!(in_pieces.snapshot().byte_count(), whole.snapshot().byte_count(), "pieces of {length}");
    }
}

/// Covers DEBUGRUN-006: a line goes on until it ends, something else is written, the writer ends it, or the output is emptied. A snapshot keeps what it has.
#[test]
fn append_written_when_the_line_was_ended_should_begin_another() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    output.append_written("a");
    let before = output.snapshot();

    // Act
    output.append_written("");
    output.append_written("b");
    output.append(plain_lines(1));
    output.append_written("c");
    output.end_written_line();
    output.append_written("d");
    let all = texts(&output);
    output.clear();
    output.append_written("e");

    // Assert
    assert_eq!(all, ["ab", "a line", "c", "d"]);
    assert_eq!(texts(&output), ["e"]);
    assert_eq!(before.line(0).map(|line| line.text), Some("a"));
}

/// Covers DEBUGRUN-006 and OUTPUT-042: a line that grows beyond a block keeps its number and the lines before it, and once it is dropped because it is too long
/// for the output, what follows is a line of its own.
#[test]
fn append_written_when_the_line_grows_beyond_the_limits_should_keep_the_other_lines_and_its_number() {
    // Arrange
    let output = OutputText::new(OutputLimits { maximum_line_count: 100, maximum_byte_count: 400 });
    output.append_written("first\nsecond\nx");
    let number = output.snapshot().number_of(2);

    // Act
    for _ in 0..3 {
        output.append_written(&"x".repeat(60));
    }
    let grown = output.snapshot();
    output.append_written(&"x".repeat(400));
    output.append_written("end");

    // Assert
    assert_eq!((0..2).map(|index| grown.line(index).map(|line| line.text)).collect::<Vec<_>>(), [Some("first"), Some("second")]);
    assert_eq!(grown.index_of(number), Some(2));
    assert_eq!((grown.line_count(), grown.line(2).map(|line| line.text.len()), grown.widest_columns()), (3, Some(181), 181));
    assert_eq!(texts(&output).last().map(String::as_str), Some("end"));
}
