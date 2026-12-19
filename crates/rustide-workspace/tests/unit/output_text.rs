//! Unit tests for [`OutputText`].

use std::{
    iter,
    path::{Path, PathBuf},
};

use crate::{FilePlace, OutputEntry, OutputLimits, OutputLineKind, OutputMessage, OutputText, Severity, SourcePosition};

/// The file the places are in.
const FILE: &str = "/shop/Customer.cs";

/// Tells `output` that `count` lines were inserted at the top of [`FILE`].
fn insert_lines(output: &OutputText, count: u32) {
    let start_of = |line: u32| SourcePosition { line: line + 1, column: Some(1) };
    output.map_through_edit(Path::new(FILE), start_of(0)..start_of(0), start_of(count));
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
