//! Unit tests for [`SaveNote`].

use std::path::{Path, PathBuf};

use crate::save_note::{NotedName, SaveNote, is_temporary_name, read_place, written_place};

#[test]
fn read_when_the_name_is_of_a_temporary_file_should_return_what_it_was_made_of() {
    for (case, old) in [("a new file", None), ("a file that was there", Some(b"old".as_slice()))] {
        for is_complete in [false, true] {
            // Arrange
            let note = SaveNote::new(old, b"new text", 7);
            let name = note.file_name("my-notes.tmp", is_complete);

            // Act
            let read = SaveNote::read(&name);

            // Assert
            assert_eq!(read, Some(NotedName::File { note, is_complete, place: "my-notes.tmp" }), "case: {case}, {name}");
            assert!(is_temporary_name(&name), "case: {case}, {name}");
        }
    }
}

/// Somebody has forged such a name, so it is still known for what it is, and [`read_place`] finds no place in it.
#[test]
fn read_when_the_place_is_empty_should_return_it_empty() {
    // Arrange
    let note = SaveNote::new(None, b"new", 1);

    // Act
    let name = note.file_name("", true);

    // Assert
    assert_eq!(SaveNote::read(&name), Some(NotedName::File { note, is_complete: true, place: "" }), "{name}");
}

#[test]
fn read_when_the_name_is_of_a_folder_should_return_its_note() {
    // Arrange
    let note = SaveNote::new(None, b"", u32::MAX);

    // Act
    let name = note.folder_name();

    // Assert
    assert_eq!(SaveNote::read(&name), Some(NotedName::Folder(note)), "{name}");
    assert!(is_temporary_name(&name), "{name}");
}

#[test]
fn read_when_the_name_is_another_one_should_return_nothing() {
    // Arrange
    let name = SaveNote::new(Some(b"old"), b"new", 1).file_name("notes.txt", true);
    let cases = [
        "notes.txt".to_owned(),
        ".rustide-save-.tmp".to_owned(),
        ".rustide-save-complete-.tmp".to_owned(),
        ".rustide-save-0123456789abcdef.tmp".to_owned(),
        name.replace(".tmp", ".bak"),
        name.replace("-3-", "-x-"),
        name.replace("-3-", "--"),
        name.replace("-3-", "-fffffffffffffffff-"),
        name.replace("-3-", "-3-0"),
        name.to_uppercase(),
    ];

    for case in cases {
        // Act
        let read = SaveNote::read(&case);

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}

/// The name tells nothing about the save then, but the file is still none of the user's.
#[test]
fn is_temporary_name_when_the_name_is_one_from_before_should_return_true() {
    // Act
    let is_temporary = is_temporary_name(".rustide-save-0123456789abcdef.tmp");

    // Assert
    assert!(is_temporary);
}

#[test]
fn is_whole_when_a_byte_or_the_length_differs_should_return_false() {
    // Arrange
    let note = SaveNote::new(Some(b"old"), b"new", 1);

    for (text, expected) in [("new", true), ("ne", false), ("new ", false), ("now", false), ("", false)] {
        // Act
        let is_whole = note.is_whole(text.as_bytes());

        // Assert
        assert_eq!(is_whole, expected, "case: {text}");
    }
}

#[test]
fn is_made_for_when_the_file_held_something_else_should_return_false() {
    // Arrange
    let (note, note_of_new_file) = (SaveNote::new(Some(b""), b"new", 1), SaveNote::new(None, b"new", 1));

    // Act
    let is_made_for = [note.is_made_for(b""), note.is_made_for(b"new"), note_of_new_file.is_made_for(b"")];

    // Assert
    assert_eq!(is_made_for, [true, false, false]);
    assert_eq!([note.is_for_new_file(), note_of_new_file.is_for_new_file()], [false, true]);
}

#[test]
fn read_place_when_it_was_written_by_written_place_should_return_the_same_path() {
    for parts in [["source", "100%.txt"], ["%2F", "%25"], ["a b", "é-.tmp"]] {
        // Arrange
        let place: PathBuf = parts.iter().collect();

        // Act
        let written = written_place(&place);

        // Assert
        assert_eq!(written.as_deref().and_then(read_place), Some(place), "{written:?}");
        assert!(written.is_some_and(|text| !text.contains(['/', '\\'])));
    }
}

#[test]
fn read_place_when_it_leads_out_of_the_folder_should_return_nothing() {
    // Arrange
    let cases =
        ["", "..", ".", "..%2Fnotes.txt", "source%2F..%2Fnotes.txt", "source%2F%2Fnotes.txt", "%2Fnotes.txt", "source%2F", "source/notes.txt", "%2fnotes.txt"];
    let cases_on_windows = ["C:%2Fnotes.txt", "C:notes.txt", r"\notes.txt", r"..\notes.txt", "notes.txt:stream"];

    for case in cases.into_iter().chain(cases_on_windows.into_iter().filter(|_| cfg!(windows))) {
        // Act
        let place = read_place(case);

        // Assert
        assert_eq!(place, None, "case: {case}");
    }
}

#[cfg(unix)]
#[test]
fn written_place_when_a_name_is_no_text_should_return_nothing() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

    // Act
    let written = written_place(Path::new(OsStr::from_bytes(b"notes-\xff.txt")));

    // Assert
    assert_eq!(written, None);
}

#[test]
fn file_name_when_the_text_was_checked_should_be_as_long_as_before() {
    // Arrange
    let note = SaveNote::new(None, b"new", 1);
    let place = written_place(Path::new("notes.txt")).expect("the name is text");

    // Act
    let names = [note.file_name(&place, false), note.file_name(&place, true)];

    // Assert
    assert_ne!(names[0], names[1]);
    assert_eq!(names[0].len(), names[1].len());
}
