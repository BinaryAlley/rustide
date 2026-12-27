//! Unit tests for [`Annotations`].

use std::{ops::Range, sync::Arc};

use rustide_text::{TextSnapshot, TextVersion};

use crate::{
    AnnotatedCommit, AnnotatedLines, CommitPerson, RepositoryPath, StoredText,
    annotations::{Annotations, ArrivingAnnotations, LineNote},
};

/// Returns what Git says of `lines` that the commit `id` changed last.
fn told(id: &str, lines: Range<usize>) -> AnnotatedLines {
    let author = CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() };
    let commit = AnnotatedCommit { id: id.to_owned(), author, author_date: None, summary: "a change".to_owned(), is_history_cut_off: false };
    AnnotatedLines { commit: Arc::new(commit), path: RepositoryPath::from_bytes(b"a.txt".to_vec()), original_first_line: 10, lines, previous: None }
}

/// Returns the notes that arrive beside `shown`, of which the commit has `stored`.
fn arriving(stored: &str, shown: &str) -> ArrivingAnnotations {
    let stored = StoredText { path: RepositoryPath::from_bytes(b"a.txt".to_vec()), text: stored.to_owned() };
    ArrivingAnnotations::new(&stored, &TextSnapshot::new(shown, TextVersion::default()))
}

/// Returns the lines of each block with the id of its commit.
fn blocks_of(annotations: &Annotations) -> Vec<(Range<usize>, Option<&str>)> {
    annotations.blocks().iter().map(|block| (block.lines.clone(), block.commit.as_ref().map(|commit| commit.id.as_str()))).collect()
}

/// Covers GITLINK-040 and GITLINK-042.
#[test]
fn to_annotations_when_lines_were_added_and_changed_should_make_blocks_of_neighbors_with_the_same_commit() {
    // Arrange
    let mut notes = arriving("a\nb\nc\nd\n", "a\nb\nnew\nc\nother\n");
    notes.take(told("1", 0..2));
    notes.take(told("2", 2..4));

    // Act
    let annotations = notes.to_annotations();

    // Assert
    assert_eq!(blocks_of(&annotations), [(0..2, Some("1")), (2..3, None), (3..4, Some("2")), (4..5, None)]);
    assert_eq!(annotations.note(5), Some(LineNote::End), "nobody wrote the empty line behind the last line break");
    assert_eq!(annotations.note(6), None);
}

/// Covers GITLINK-040: two groups of lines of one commit are one block.
#[test]
fn to_annotations_when_git_tells_neighbors_apart_should_join_them() {
    // Arrange
    let mut notes = arriving("a\nb\n", "a\nb\n");
    notes.take(told("1", 1..2));
    notes.take(told("1", 0..1));

    // Act
    let annotations = notes.to_annotations();

    // Assert
    assert_eq!(blocks_of(&annotations), [(0..2, Some("1"))]);
}

/// Covers GITLINK-044: what has not come yet is no block and is not called uncommitted.
#[test]
fn to_annotations_when_only_a_part_has_come_should_leave_the_rest_open() {
    // Arrange
    let mut notes = arriving("a\nb\nc\n", "a\nb\nc\n");
    notes.take(told("1", 1..2));

    // Act
    let annotations = notes.to_annotations();

    // Assert
    assert_eq!(blocks_of(&annotations), [(1..2, Some("1"))]);
    assert_eq!(annotations.note(0), Some(LineNote::Awaited));
    assert!(!notes.is_complete());
}

/// Covers GITLINK-044: line breaks do not count, and Git counts line feeds alone.
#[test]
fn note_when_the_line_breaks_are_others_should_find_the_line_that_git_counts() {
    // Arrange
    let cases = [("Windows breaks in the file", "a\nb\nc", "a\r\nb\r\nc", 2), ("carriage returns alone in the commit", "a\rb\nc", "a\nb\nc", 1)];

    for (case, stored, shown, line_of_last) in cases {
        let mut notes = arriving(stored, shown);
        notes.take(told("1", 0..line_of_last));
        notes.take(told("2", line_of_last..line_of_last + 1));
        assert!(notes.is_complete(), "case: {case}");

        // Act
        let note = notes.to_annotations().note(2);

        // Assert
        let Some(LineNote::Committed { told, original_line }) = note else { panic!("case: {case}: {note:?}") };
        assert_eq!((told.commit.id.as_str(), original_line), ("2", 10), "case: {case}");
    }
}

/// Covers GITLINK-044: the lines in view are found again in the commit.
#[test]
fn first_lines_when_lines_were_added_above_should_name_the_lines_of_the_commit() {
    // Arrange
    let notes = arriving("a\nb\nc\nd\n", "new\nnew\na\nb\nc\nd\n");

    // Act
    let lines = [notes.first_lines(&(3..5)), notes.first_lines(&(0..2)), notes.first_lines(&(50..60))];

    // Assert
    assert_eq!(lines, [Some(1..3), None, None]);
}

/// Covers GITLINK-044: lines that Git tells of and that the text does not have change nothing.
#[test]
fn take_when_the_lines_are_past_the_end_should_keep_what_is_known() {
    // Arrange
    let mut notes = arriving("a\n", "a\n");

    // Act
    notes.take(told("1", 5..usize::MAX));

    // Assert
    assert_eq!(blocks_of(&notes.to_annotations()), []);
}

/// Covers GITLINK-042: a line that differs from the one of the commit only in white space at its ends keeps its commit, and one with other white space inside
/// does not.
#[test]
fn to_annotations_when_only_white_space_at_the_ends_differs_should_keep_the_commit() {
    // Arrange
    let mut notes = arriving("one\ntwo\nthree four\n", "\tone\ntwo  \nthree  four\n");
    notes.take(told("1", 0..3));

    // Act
    let annotations = notes.to_annotations();

    // Assert
    assert_eq!(blocks_of(&annotations), [(0..2, Some("1")), (2..3, None)]);
}
