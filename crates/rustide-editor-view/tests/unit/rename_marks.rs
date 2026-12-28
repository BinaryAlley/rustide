//! Unit tests for the places of an open rename in one editor.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_editor::{ColumnLayout, NamePlaces};
use rustide_language::{ChangedText, RenamePlace, RenamePlaceKind, RenamedFile, Utf16Place};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{
    rename_marks::{ShownPlaces, places_in},
    rename_preview::ConflictsByFile,
};

/// The text with the places. The first letter takes more bytes than code units.
const TEXT: &str = "é Cart Cart";

/// Returns the file with places at `starts`, each 4 code units long, of the document at version 3.
fn file(starts: &[u32]) -> RenamedFile {
    let place = |start: &u32| RenamePlace { range: Utf16Place::new(*start)..Utf16Place::new(start + 4), kind: RenamePlaceKind::Code };
    RenamedFile { path: PathBuf::from("Cart.cs"), text: ChangedText::Open(TextVersion::new(3)), places: starts.iter().map(place).collect() }
}

/// Returns `text` at `version`.
fn text(text: &str, version: u64) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::new(version))
}

/// Returns the bytes from `start` to `end`.
fn bytes(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

#[test]
fn places_in_when_the_text_is_the_one_searched_should_convert_and_share_them() {
    // Arrange
    let (searched, own) = (text(TEXT, 3), text(TEXT, 8));
    let worked_out = |known| places_in(Some(&file(&[2, 7])), Some(&searched), &own, ColumnLayout::from(4), known);

    // Act
    let first = worked_out(None).expect("the places are in the text");
    let second = worked_out(Some(Arc::clone(&first))).expect("the places are in the text");

    // Assert
    assert_eq!(first.ranges().as_ref(), [bytes(3, 7), bytes(8, 12)]);
    assert!(Arc::ptr_eq(&first, &second), "another editor draws the same places");
}

#[test]
fn places_in_when_the_places_are_not_for_the_text_should_return_none() {
    let cases: [(&str, &[u32], Option<TextSnapshot>); 3] =
        [("another text", &[2], Some(text("é Cart", 3))), ("a text that nobody knows", &[2], None), ("places out of order", &[7, 2], Some(text(TEXT, 3)))];
    for (case, starts, searched) in cases {
        // Act
        let places: Option<Arc<NamePlaces>> = places_in(Some(&file(starts)), searched.as_ref(), &text(TEXT, 3), ColumnLayout::from(4), None);

        // Assert
        assert!(places.is_none(), "case: {case}");
    }
}

#[test]
fn shown_places_when_the_rename_was_started_elsewhere_should_mark_all_as_others() {
    for (start, has_start) in [(Some(8), true), (Some(4), false), (None, false)] {
        // Arrange
        let places = places_in(Some(&file(&[2, 7])), Some(&text(TEXT, 3)), &text(TEXT, 3), ColumnLayout::from(4), None).expect("the places are in the text");

        // Act
        let shown = ShownPlaces::new(places, start.map(ByteOffset::new), TextVersion::new(3)).expect("the places are in order");

        // Assert
        let others = shown.others.touching(bytes(0, 12), |offset, _| offset);
        assert_eq!((shown.start.is_some(), others.len()), (has_start, if has_start { 1 } else { 2 }), "{start:?}");
    }
}

/// Covers RENAME-016 for an answer that does not fit the text: what overlaps or reaches past the text is left out, and the rest is framed.
#[test]
fn follow_conflicts_when_some_are_not_in_the_text_should_leave_these_out() {
    // Arrange
    let places = places_in(Some(&file(&[2])), Some(&text(TEXT, 3)), &text(TEXT, 3), ColumnLayout::from(4), None).expect("the place is in the text");
    let mut shown = ShownPlaces::new(places, None, TextVersion::new(3)).expect("the place is in order");
    let range = |start, end| Utf16Place::new(start)..Utf16Place::new(end);
    let told = ConflictsByFile::from([(PathBuf::from("Cart.cs"), vec![range(2, 6), range(3, 9), range(7, 11), range(900, 950), range(9, 8)])]);

    for (path, expected) in [("Cart.cs", vec![bytes(3, 7), bytes(8, 12)]), ("Shelf.cs", Vec::new())] {
        // Act
        shown.follow_conflicts(&Arc::new(told.clone()), Path::new(path));

        // Assert
        let marked = shown.conflicts.as_ref().map_or_default(|(_, marks)| marks.touching(bytes(0, 12), |offset, _| offset));
        assert_eq!(marked, expected, "{path}");
    }
}
