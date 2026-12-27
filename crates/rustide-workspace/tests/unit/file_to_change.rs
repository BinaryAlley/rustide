//! Unit tests for [`FileToChange`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_text::{TextSnapshot, TextVersion, apply_edits};

use super::{ExpectedText, FileToChange, MAXIMUM_EDIT_COUNT, MAXIMUM_FILE_COUNT};
use crate::FileEditsError;

/// The SHA-256 of "abc" (FIPS 180-2, appendix B.1).
const HASH_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

/// Returns the absolute path of the file `name` in a folder that is not there.
fn path_of(name: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\work" } else { "/work" };
    Path::new(root).join(name)
}

/// Returns the edit that puts `text` from `start` to `end`.
fn edit(start: u32, end: u32, text: &str) -> DocumentChange {
    DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: text.to_owned() }
}

/// Returns `edits` of version 3 of the open document of the file `name`.
fn in_document(name: &str, edits: Vec<DocumentChange>) -> FileEdits {
    FileEdits { path: path_of(name).to_string_lossy().into_owned(), version: Some(3), text_hash: None, edits }
}

/// Returns `text` as version 3 of a document.
fn text_of(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::new(3))
}

/// Covers RENAME-030: an entry says by its version or by its hash which text it is for.
#[test]
fn check_all_when_the_files_are_fine_should_keep_them_in_order() {
    // Arrange
    let closed = FileEdits { version: None, text_hash: Some(HASH_OF_ABC.to_owned()), ..in_document("b.cs", vec![edit(0, 1, "x")]) };

    // Act
    let files = FileToChange::check_all(vec![in_document("a.cs", vec![edit(0, 0, "x")]), closed]).expect("both can be used");

    // Assert
    let told: Vec<_> = files.iter().map(|file| (file.path().to_path_buf(), file.expected().clone())).collect();
    let expected = [(path_of("a.cs"), ExpectedText::Version(TextVersion::new(3))), (path_of("b.cs"), ExpectedText::Hash(HASH_OF_ABC.to_owned()))];
    assert_eq!(told, expected);
}

/// Covers RENAME-030 and RENAME-033: one entry that cannot be used makes the whole answer useless.
#[test]
fn check_all_when_one_file_cannot_be_used_should_refuse_all_of_them() {
    // Arrange
    let good = || in_document("a.cs", vec![edit(0, 0, "x")]);
    let other = || in_document("b.cs", vec![edit(0, 0, "x")]);
    let with_hash = |hash: &str| FileEdits { version: None, text_hash: Some(hash.to_owned()), ..other() };
    let again = |path: PathBuf| FileEdits { path: path.to_string_lossy().into_owned(), ..other() };
    let unclear = || FileEditsError::UnclearText { path: path_of("b.cs") };
    let mut cases = vec![
        ("a relative path", again("b.cs".into()), FileEditsError::NotAbsolute { path: "b.cs".into() }),
        ("no path", again(PathBuf::new()), FileEditsError::NotAbsolute { path: PathBuf::new() }),
        ("the same path", good(), FileEditsError::Twice { path: path_of("a.cs") }),
        ("neither version nor hash", FileEdits { version: None, ..other() }, unclear()),
        ("version and hash", FileEdits { version: Some(3), ..with_hash(HASH_OF_ABC) }, unclear()),
        ("a short hash", with_hash("ba7816bf"), unclear()),
        ("a hash in capitals", with_hash(&HASH_OF_ABC.to_uppercase()), unclear()),
        ("a hash that is none", with_hash(&"g".repeat(64)), unclear()),
    ];
    if cfg!(windows) {
        cases.push(("other capitals", again(path_of("A.CS")), FileEditsError::Twice { path: path_of("A.CS") }));
        cases.push(("other separators", again("C:/work/a.cs".into()), FileEditsError::Twice { path: "C:/work/a.cs".into() }));
        cases.push(("a detour", again(path_of("sub").join("..").join("a.cs")), FileEditsError::Twice { path: path_of("a.cs") }));
    }

    for (case, second, expected) in cases {
        // Act
        let result = FileToChange::check_all(vec![good(), second]);

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
    }
}

/// Covers RENAME-033: the limits of RENAME-027 hold for all files together.
#[test]
fn check_all_when_the_answer_is_at_a_limit_should_refuse_what_is_beyond() {
    // Arrange
    let files = |count: usize| (0..count).map(|number| in_document(&format!("{number}.cs"), Vec::new())).collect::<Vec<_>>();
    let edits = |count: usize| vec![in_document("a.cs", vec![edit(0, 0, ""); count - 1]), in_document("b.cs", vec![edit(0, 0, "")])];
    let cases = [
        ("all files", files(MAXIMUM_FILE_COUNT), None),
        ("a file too many", files(MAXIMUM_FILE_COUNT + 1), Some(FileEditsError::TooManyFiles { count: MAXIMUM_FILE_COUNT + 1 })),
        ("all edits", edits(MAXIMUM_EDIT_COUNT), None),
        ("an edit too many", edits(MAXIMUM_EDIT_COUNT + 1), Some(FileEditsError::TooManyEdits { count: MAXIMUM_EDIT_COUNT + 1 })),
    ];

    for (case, answer, expected) in cases {
        // Act
        let result = FileToChange::check_all(answer);

        // Assert
        assert_eq!(result.err(), expected, "case: {case}");
    }
}

/// Covers RENAME-030: the version decides for an open document, and the hash of the text, with its line ends as they are, for any other file.
#[test]
fn is_when_asked_about_a_text_should_know_its_own_only() {
    // Arrange
    let version = ExpectedText::Version(TextVersion::new(3));
    let hash = ExpectedText::Hash(HASH_OF_ABC.to_owned());
    let cases = [
        (&version, text_of("abc"), true),
        (&version, TextSnapshot::new("abc", TextVersion::new(4)), false),
        (&hash, text_of("abc"), true),
        (&hash, TextSnapshot::new("abc", TextVersion::new(9)), true),
        (&hash, text_of("abd"), false),
        (&hash, text_of("abc\n"), false),
        (&hash, text_of(""), false),
    ];

    for (expected_text, text, expected) in cases {
        // Act
        let is_expected = expected_text.is(&text);

        // Assert
        assert_eq!(is_expected, expected, "{expected_text:?}: {text:?}");
    }
}

/// Covers RENAME-029: the places count UTF-16 code units, and the edits refer to the text before all of them.
#[test]
fn edits_in_when_the_text_has_long_characters_should_find_the_places() {
    // Arrange
    let answer = in_document("a.cs", vec![edit(1, 3, "b"), edit(3, 3, "c"), edit(4, 5, "")]);
    let file = FileToChange::check_all(vec![answer]).expect("it can be used").remove(0);
    let text = text_of("é😀aé");

    // Act
    let edits = file.edits_in(&text).expect("the places are in the text");

    // Assert
    assert_eq!(apply_edits(&text.to_text(), edits.edits()), Ok("ébca".to_owned()));
}

/// Covers RENAME-033: places outside the text, inside a character, out of order or overlapping.
#[test]
fn edits_in_when_a_place_cannot_be_used_should_refuse_it() {
    // Arrange
    let cases = [
        ("start and end outside", vec![edit(6, 7, "")]),
        ("end outside", vec![edit(0, 6, "")]),
        ("far outside", vec![edit(0, u32::MAX, "")]),
        ("start inside a character", vec![edit(2, 3, "")]),
        ("end inside a character", vec![edit(0, 2, "")]),
        ("end before the start", vec![edit(3, 1, "")]),
        ("out of order", vec![edit(3, 4, ""), edit(0, 1, "")]),
        ("overlapping", vec![edit(0, 3, ""), edit(1, 4, "")]),
    ];

    for (case, edits) in cases {
        let file = FileToChange::check_all(vec![in_document("a.cs", edits)]).expect("the text is not known yet").remove(0);

        // Act
        let result = file.edits_in(&text_of("a😀bc"));

        // Assert
        let error = result.expect_err("no such place is in the text");
        assert!(matches!(&error, FileEditsError::WrongPlace { path, .. } if *path == path_of("a.cs")), "case: {case}: {error}");
    }
}
