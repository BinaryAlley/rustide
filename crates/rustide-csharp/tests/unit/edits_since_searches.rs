//! Unit tests for [`EditsSinceSearches`].

use std::path::Path;

use rustide_platform::DISKS_USUALLY_IGNORE_CASE;
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::edits_since_searches::EditsSinceSearches;

/// Takes note in `edits` that a line was put before the text of the document at `path`.
fn insert_line(edits: &EditsSinceSearches, path: &Path) {
    let (before, after) = (TextSnapshot::new("class Shelf;", TextVersion::new(1)), TextSnapshot::new("\nclass Shelf;", TextVersion::new(2)));
    edits.record(path, &before, &after, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(1) }.into()));
}

/// Covers FINDREF-029: only the edits since a search began move its places.
#[test]
fn of_when_searches_began_at_different_times_should_return_the_edits_since_each() {
    // Arrange
    let edits = EditsSinceSearches::default();
    let (shelf, basket) = (Path::new("C:/Shop/Shelf.cs"), Path::new("C:/Shop/Basket.cs"));
    insert_line(&edits, shelf);
    let first = edits.begin();
    insert_line(&edits, shelf);
    let second = edits.begin();
    insert_line(&edits, shelf);

    // Act
    let counts = [&first, &second].map(|search| (search.of(shelf).len(), search.of(basket).len()));

    // Assert
    assert_eq!(counts, [(2, 0), (1, 0)]);
}

/// Covers FINDREF-029: what lies between two places that changed at once stays, and moves with the first of them.
#[test]
fn record_when_two_places_changed_at_once_should_keep_what_is_between_them() {
    // Arrange
    let edits = EditsSinceSearches::default();
    let shelf = Path::new("C:/Shop/Shelf.cs");
    let search = edits.begin();
    let mut buffer = TextBuffer::new("new Shelf();");
    let before = buffer.snapshot();
    let after = buffer
        .apply(&[TextEdit::insert(ByteOffset::new(0), "\n"), TextEdit::insert(before.length(), "\n")])
        .expect("the edits are in order and on character boundaries");
    let changes = buffer.changed_places_since(before.version()).expect("the version is the buffer's own");
    let [name, moved_name] = [1, 2].map(|line| SourcePosition { line, column: Some(5) });

    // Act
    edits.record(shelf, &before, &after, changes);

    // Assert
    let known: Vec<_> = search.of(shelf).iter().map(|edit| (edit.place_deleting(name), edit.map(name))).collect();
    assert_eq!(known, [(None, moved_name)]);
}
/// The edits would pile up for as long as a file is open otherwise.
#[test]
fn drop_when_the_last_search_ends_should_forget_the_edits() {
    // Arrange
    let edits = EditsSinceSearches::default();
    let shelf = Path::new("C:/Shop/Shelf.cs");
    let (first, second) = (edits.begin(), edits.begin());
    insert_line(&edits, shelf);

    // Act
    drop(first);
    let while_one_runs = second.of(shelf).len();
    drop(second);

    // Assert
    insert_line(&edits, shelf);
    let state = edits.state.lock();
    assert_eq!((while_one_runs, state.edited_paths.len(), state.log.next_number()), (1, 0, 0));
}

/// Covers FINDREF-029: a file that was closed during the search has the text of the disk again.
#[test]
fn forget_when_a_document_is_closed_should_forget_only_its_edits() {
    // Arrange
    let edits = EditsSinceSearches::default();
    let (shelf, basket) = (Path::new("C:/Shop/Shelf.cs"), Path::new("C:/Shop/Basket.cs"));
    let search = edits.begin();
    insert_line(&edits, shelf);
    insert_line(&edits, basket);

    // Act
    edits.forget(shelf);

    // Assert
    assert_eq!((search.of(shelf).len(), search.of(basket).len()), (0, 1));
}

/// The language host writes a path as the project does, which may have other capitals than the document was opened with.
#[test]
fn of_when_the_path_is_written_with_other_capitals_should_go_by_what_disks_usually_do() {
    // Arrange
    let edits = EditsSinceSearches::default();
    let search = edits.begin();
    insert_line(&edits, Path::new("C:/Shop/Shelf.cs"));

    // Act
    let count = search.of(Path::new("C:/shop/shelf.cs")).len();

    // Assert
    assert_eq!(count, usize::from(DISKS_USUALLY_IGNORE_CASE));
}
