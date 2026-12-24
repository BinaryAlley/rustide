//! Integration tests for text documents that come back with a solution (specs/shell/solution-folder-state.md): they are where they were, are read one after the
//! other, and leave the language service alone until they are shown.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_editor_view::EditorView;
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::{DocumentEntry, ReadingTurns};
use rustide_workspace::{DocumentPlace, PlacedSelection};
use serde_json::json;

use crate::{
    changed_knowledge::{SAMPLE, classifications_on, editor_that_knows_nothing, learn_names},
    editor_fixture::EditorFixture,
};

/// Returns the position before the byte `offset` of `line`, both counted from 0.
fn position(line: usize, offset: usize) -> TextPosition {
    TextPosition::new(LineIndex::new(line), ByteOffset::new(offset))
}

/// Returns a place with one selection from `anchor` to `head`, with `first_line` as the first line in view and scrolled right by `first_column` columns.
fn place(anchor: TextPosition, head: TextPosition, first_line: usize, first_column: usize) -> DocumentPlace {
    DocumentPlace { selections: vec![PlacedSelection { anchor, head }], main: 0, first_line: LineIndex::new(first_line), first_column }
}

/// Opens the file at `path` at `wanted` and makes it the active document, without letting it load.
fn open_at(fixture: &EditorFixture, path: &Path, wanted: DocumentPlace) -> DocumentEntry {
    fixture.context.update(|app| {
        let view = EditorView::open(path.to_path_buf(), app);
        let entry = DocumentEntry::new(&view, app);
        entry.put_place(wanted, app);
        let opened = entry.clone();
        fixture.documents.update(app, |well, context| well.open(opened, context));
        entry
    })
}

/// Opens the files at `paths` together, so that they stand in line to be read.
fn open_together(fixture: &EditorFixture, paths: &[PathBuf]) -> Vec<DocumentEntry> {
    fixture.context.update(|app| {
        ReadingTurns::line_up(app, |open_app| {
            let views = paths.iter().map(|path| EditorView::open(path.clone(), open_app)).collect::<Vec<_>>();
            views.iter().map(|view| DocumentEntry::new(view, open_app)).collect()
        })
    })
}

/// Covers SOLSTATE-021 and SOLSTATE-026: carets, selections and the scroll position both ways are as they were, with a window and without one, and the
/// navigation history knows nothing of it.
#[test]
fn put_place_when_the_document_is_still_loading_should_be_where_it_was_afterwards() {
    for has_window in [false, true] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let _window = has_window.then(|| fixture.open_window());
        let path = fixture.file("Customer.txt", "a line\n".repeat(500) + &"x".repeat(900)).expect("the file can be written");
        let mut wanted = place(position(300, 2), position(302, 4), 290, 7);
        wanted.selections.push(PlacedSelection { anchor: position(310, 1), head: position(310, 1) });
        wanted.main = 1;

        // Act
        let entry = open_at(&fixture, &path, wanted.clone());
        let while_loading = fixture.context.read(|app| (entry.is_loading(app), entry.place(app)));
        fixture.settle();

        // Assert
        assert_eq!(while_loading, (true, Some(wanted.clone())), "it can be remembered before it was read");
        assert_eq!(fixture.context.read(|app| entry.place(app)), Some(wanted), "with a window: {has_window}");
        assert_eq!(fixture.state().get("firstVisibleLine"), Some(&json!(291)), "with a window: {has_window}");
        assert_eq!(fixture.navigation_history().get("canNavigateBackward"), Some(&json!(false)));
    }
}

/// Covers SOLSTATE-021: when the file has changed, each end of a selection is as near as the text allows, and the first line in view is the last there is.
#[test]
fn put_place_when_the_text_is_shorter_should_be_as_near_as_it_allows() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Customer.txt", "one\nä\nthree").expect("the file can be written");
    let cases = [
        (place(position(0, 1), position(90, 4), 80, 2), place(position(0, 1), position(2, 4), 2, 2)),
        (place(position(0, 99), position(1, 1), 1, 0), place(position(0, 3), position(1, 0), 1, 0)),
        (place(position(usize::MAX, usize::MAX), position(usize::MAX, usize::MAX), usize::MAX, 0), place(position(2, 5), position(2, 5), 2, 0)),
    ];

    for (wanted, expected) in cases {
        // Act
        let entry = open_at(&fixture, &path, wanted.clone());
        fixture.settle();

        // Assert
        assert_eq!(fixture.context.read(|app| entry.place(app)), Some(expected), "wanted: {wanted:?}");
        fixture.run("file.close", &[]);
    }
}

/// Covers SOLSTATE-032: a scroll position far to the right of the text leaves the text in view.
#[test]
fn put_place_when_the_column_is_past_every_line_should_stay_at_the_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Customer.txt", "one\ntwo").expect("the file can be written");

    // Act
    let entry = open_at(&fixture, &path, place(position(0, 0), position(0, 0), 0, usize::MAX));
    fixture.settle();

    // Assert
    let column = fixture.context.read(|app| entry.place(app)).map(|place| place.first_column);
    assert!(column.is_some_and(|column| column <= 3), "the view begins at the column {column:?}");
}

/// Covers SOLSTATE-022: the document on screen is read before any other file is, and all are read in the end.
#[test]
fn open_when_many_documents_are_opened_together_should_read_the_first_before_the_others() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let paths: Vec<PathBuf> = (0..200).map(|number| fixture.file(&format!("{number}.txt"), "text").expect("the file can be written")).collect();
    let entries = open_together(&fixture, &paths);
    let read_count = || fixture.context.read(|app| entries.iter().filter(|entry| !entry.is_loading(app)).count());

    // Act
    while read_count() == 0 {
        assert!(fixture.context.executor().tick(), "a file is read in the end");
    }

    // Assert
    assert_eq!(read_count(), 1);
    assert!(!fixture.context.read(|app| entries[0].is_loading(app)), "another document was read first");
    fixture.settle();
    assert_eq!(read_count(), entries.len());
}

/// Covers SOLSTATE-034: a document that came back asks the language service nothing before it is shown for the first time, and is colored then.
#[test]
fn set_visibility_when_a_document_came_back_should_ask_for_its_colors_the_first_time() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    learn_names(&service);
    let paths = ["First.cs", "Second.cs"].map(|name| fixture.file(name, SAMPLE).expect("the file can be written"));
    let entries = open_together(&fixture, &paths);
    fixture.settle();
    fixture.wait_for_whole_semantic_classification(&service);
    let asked_before = service.classify_calls().len();

    // Act
    fixture.context.update(|app| fixture.documents.update(app, |well, context| well.open(entries[1].clone(), context)));
    fixture.settle();
    fixture.wait_for_whole_semantic_classification(&service);

    // Assert
    assert_eq!(asked_before, 0);
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]]);
}

/// Covers the edge case of SOLSTATE-023: only a file that is no text is one that cannot be shown; one that cannot be read may be there again.
#[test]
fn is_not_showable_when_a_file_was_read_should_be_true_for_what_is_no_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let missing = fixture.file("Missing.txt", "").expect("the file can be written");
    fs::remove_file(&missing).expect("the file can be removed");
    let cases = [
        (fixture.file("Text.txt", "text").expect("the file can be written"), false),
        (fixture.file("Picture.txt", [0x00, 0xFF, 0xFE, 0x00, 0x80, 0x00]).expect("the file can be written"), true),
        (missing, false),
    ];

    for (path, expected) in cases {
        // Act
        let entry = open_at(&fixture, &path, place(position(0, 0), position(0, 0), 0, 0));
        fixture.settle();

        // Assert
        assert_eq!(fixture.context.read(|app| entry.is_not_showable(app)), expected, "path: {}", path.display());
    }
}
