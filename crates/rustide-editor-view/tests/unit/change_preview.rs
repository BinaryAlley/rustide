//! Unit tests for the files of the dialog Preview Changes.

use std::{path::Path, sync::atomic::AtomicBool};

use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};

use crate::{
    change_preview::{EMPTY_LINES, MOST_CHARACTERS, PreviewedFile},
    quick_action_preview::FileToPreview,
};

/// Returns `path` with the open text `before`, in which everything becomes `after`.
fn changed_file(path: &Path, before: &str, after: &str) -> FileToPreview {
    let end = Utf16Offset::new(before.encode_utf16().count().try_into().unwrap_or_default());
    let edits = vec![DocumentChange { start: Utf16Offset::new(0), end, text: after.to_owned() }];
    let edits = FileEdits { path: path.to_string_lossy().into_owned(), version: Some(0), text_hash: None, edits };
    FileToPreview { edits, open_text: Some(TextSnapshot::new(before, TextVersion::new(0))), classifier: None }
}

/// Returns what `files` would be after their change.
fn previewed(files: Vec<FileToPreview>) -> Result<Option<Vec<PreviewedFile>>, String> {
    PreviewedFile::try_new_all(files, EncodingDetection::default(), &AtomicBool::new(false))
}

/// Returns what the places of `file` say, the text behind the start of each up to the end of its line, and the marked texts.
fn written(file: &PreviewedFile) -> Vec<(String, String, Vec<String>)> {
    let text = file.text().snapshot.to_text();
    let place = |found: &super::PreviewedPlace| {
        let marks = found.marks.iter().map(|mark| text.get(mark.start.get()..mark.end.get()).unwrap_or("outside").to_owned());
        let behind = text.get(found.start.get()..).unwrap_or("outside").lines().next().unwrap_or_default();
        (found.label.clone(), behind.to_owned(), marks.collect())
    };
    file.places().iter().map(place).collect()
}

/// Covers QUICKACT-011: a place has the first line with text as its row, and each of its lines is marked from its text to its end.
#[test]
fn try_new_all_when_lines_change_should_name_and_mark_the_places() {
    type Case = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str, &'static [&'static str])]);
    let cases: [Case; 6] = [
        ("an added line", "one\ntwo\n", "one\n    new\ntwo\n", &[("new", "new", &["new"])]),
        ("two places", "one\ntwo\nthree\n", "1\ntwo\n\t3\n", &[("1", "1", &["1"]), ("3", "3", &["3"])]),
        ("lines that follow each other", "one\ntwo\n", "one\n\n  a\n  b\ntwo\n", &[("a", "a", &["a", "b"])]),
        ("a removed line", "one\n  old\ntwo\n", "one\ntwo\n", &[("old", "two", &[])]),
        ("removed at the end", "one\nold", "one\n", &[("old", "", &[])]),
        ("only an empty line", "one\ntwo\n", "one\n\ntwo\n", &[(EMPTY_LINES, "", &[])]),
    ];
    for (case, before, after, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder can be made");

        // Act
        let files = previewed(vec![changed_file(&folder.path().join("Cart.cs"), before, after)]);

        // Assert
        let files = files.expect("the change fits").expect("nobody stops it");
        let expected: Vec<_> = expected
            .iter()
            .map(|(label, behind, marks)| ((*label).to_owned(), (*behind).to_owned(), marks.iter().map(|mark| (*mark).to_owned()).collect::<Vec<_>>()))
            .collect();
        assert_eq!(files.iter().map(written).collect::<Vec<_>>(), [expected], "case: {case}");
    }
}

/// Covers RENAME-038: there is one place for each line of the old text with edits, also for lines that follow each other, and it knows how many these are.
#[test]
fn try_new_by_line_when_lines_have_several_edits_should_have_one_place_for_each_line() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let mut file = changed_file(&folder.path().join("Cart.cs"), "a a\n  a\nb\na", "");
    let edit = |start: u32| DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(start + 1), text: "long".to_owned() };
    file.edits.edits = [0, 2, 6, 10].map(edit).to_vec();

    // Act
    let files = PreviewedFile::try_new_by_line(vec![file], EncodingDetection::default(), &AtomicBool::new(false));

    // Assert
    let files = files.expect("the change fits").expect("nobody stops it");
    let found: Vec<_> = files.iter().map(|shown| (shown.index, shown.edit_counts.clone())).collect();
    let labels: Vec<_> = files.iter().flat_map(|shown| written(&shown.previewed)).map(|(label, ..)| label).collect();
    assert_eq!(found, [(0, vec![2, 1, 1])]);
    assert_eq!(labels, ["long long", "long", "long"]);
}

/// Covers QUICKACT-011: the text is the whole one after the change, and a file that stays as it is has no row.
#[test]
fn try_new_all_when_a_file_stays_as_it_is_should_leave_it_out() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let same = changed_file(&folder.path().join("Same.cs"), "one\n", "one\n");
    let other = changed_file(&folder.path().join("Cart.cs"), "one\r\ntwo\r\n", "one\r\n2\r\n");

    // Act
    let files = previewed(vec![same, other]).expect("the change fits").expect("nobody stops it");

    // Assert
    let texts: Vec<_> = files.iter().map(|file| (file.name(), file.text().snapshot.to_text())).collect();
    assert_eq!(texts, [("Cart.cs".to_owned(), "one\r\n2\r\n".to_owned())]);
}

/// Covers QUICKACT-011: the row of a very long line is cut, its mark is not.
#[test]
fn try_new_all_when_a_line_is_very_long_should_cut_its_row() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let long = "\u{e4}".repeat(MOST_CHARACTERS * 2);

    // Act
    let files = previewed(vec![changed_file(&folder.path().join("Cart.cs"), "one\n", &format!("{long}\n"))]).expect("the change fits");

    // Assert
    let places: Vec<_> = files.unwrap_or_default().iter().flat_map(written).collect();
    let (label, _, marks) = places.first().expect("there is a place");
    assert_eq!((label.chars().count(), marks.as_slice()), (MOST_CHARACTERS, [long].as_slice()));
}

/// Covers QUICKACT-011: a change for another text is refused, and one that nobody waits for any more ends without a result.
#[test]
fn try_new_all_when_the_change_cannot_be_shown_should_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Cart.cs");
    let mut outdated = changed_file(&path, "one\n", "two\n");
    outdated.edits.version = Some(7);

    // Act
    let refused = previewed(vec![outdated]);
    let stopped = PreviewedFile::try_new_all(vec![changed_file(&path, "one\n", "two\n")], EncodingDetection::default(), &AtomicBool::new(true));

    // Assert
    assert!(refused.is_err_and(|reason| reason.contains("another text")));
    assert!(stopped.is_ok_and(|files| files.is_none()));
}

/// Covers QUICKACT-011: a change in very many places has a row for each.
#[test]
fn try_new_all_when_very_many_places_change_should_have_all_of_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let lines = |name: &str| (0..20_000).map(|number| format!("same {number}\n{name} {number}\n")).collect::<Vec<_>>().concat();

    // Act
    let files = previewed(vec![changed_file(&folder.path().join("Cart.cs"), &lines("old"), &lines("new"))]).expect("the change fits");

    // Assert
    let files = files.unwrap_or_default();
    let places = files.first().map_or(&[][..], PreviewedFile::places);
    assert_eq!(places.len(), 20_000);
    assert_eq!(places.last().map(|place| place.label.as_str()), Some("new 19999"));
}

/// Covers QUICKACT-011: a line whose end alone changes is a changed line, so the file is not left out as one that stays as it is.
#[test]
fn try_new_all_when_only_line_ends_change_should_show_their_lines() {
    type Case = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str, &'static [&'static str])]);
    let cases: [Case; 3] = [
        ("every line", "one\r\n  two\r\n", "one\n  two\n", &[("one", "one", &["one", "two"])]),
        ("two lines apart", "one\r\ntwo\nthree\r\n", "one\ntwo\nthree\n", &[("one", "one", &["one"]), ("three", "three", &["three"])]),
        ("an empty line", "one\n\r\ntwo", "one\n\ntwo", &[(EMPTY_LINES, "", &[])]),
    ];
    for (case, before, after, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder can be made");

        // Act
        let files = previewed(vec![changed_file(&folder.path().join("Cart.cs"), before, after)]);

        // Assert
        let files = files.expect("the change fits").expect("nobody stops it");
        let expected: Vec<_> = expected
            .iter()
            .map(|(label, behind, marks)| ((*label).to_owned(), (*behind).to_owned(), marks.iter().map(|mark| (*mark).to_owned()).collect::<Vec<_>>()))
            .collect();
        assert_eq!(files.iter().map(written).collect::<Vec<_>>(), [expected], "case: {case}");
    }
}
