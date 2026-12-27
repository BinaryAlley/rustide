//! Unit tests for [`NotesMargin`].

use std::{ops::Range, sync::Arc};

use crate::text_with_notes::{MarginNote, NoteFill, NotesMargin};

/// Returns the margin with a note for each of `lines`, while the caret is in `caret_line`.
fn margin(lines: &[Range<usize>], caret_line: usize) -> NotesMargin {
    let note = |noted: &Range<usize>| MarginNote { lines: noted.clone(), link: "a1b2c3d4".into(), text: "Ada Example".into(), end: "2026-01-02".into() };
    NotesMargin { notes: lines.iter().map(note).collect::<Vec<_>>().into(), caret_line, gap: 6.0 }
}

/// Covers GITLINK-040.
#[test]
fn note_of_when_lines_have_no_note_should_find_only_those_that_have_one() {
    // Arrange
    let margin = margin(&[0..2, 2..3, 5..6], 0);

    // Act
    let numbers: Vec<Option<usize>> = (0..7).map(|line| margin.note_of(line).map(|(number, _)| number)).collect();

    // Assert
    assert_eq!(numbers, [Some(0), Some(0), Some(1), None, None, Some(2), None]);
}

/// Covers GITLINK-040: two fills in turn, and a third beside the caret.
#[test]
fn fill_of_when_the_caret_is_beside_a_note_should_differ_from_the_two_fills_in_turn() {
    // Arrange
    let margin = margin(&[0..2, 2..3, 3..6, 6..7], 4);

    // Act
    let fills: Vec<NoteFill> = margin.notes.iter().enumerate().map(|(number, note)| margin.fill_of(number, note)).collect();

    // Assert
    assert_eq!(fills, [NoteFill::Even, NoteFill::Odd, NoteFill::Caret, NoteFill::Odd]);
}

/// Covers GITLINK-044: no notes yet is no fault.
#[test]
fn note_of_when_there_are_no_notes_should_find_none() {
    // Act
    let note = margin(&[], 0).note_of(0).map(|(number, _)| number);

    // Assert
    assert_eq!((note, Arc::strong_count(&margin(&[], 0).notes)), (None, 1));
}
