//! Unit tests for [`SolutionSaves`].

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::is_hidden_folder;
use rustide_testkit::link_folder;
use rustide_text::{ByteOffset, EncodingDetection, TextEdit, TextEncoding};
use tempfile::TempDir;

use crate::{FileChange, KnownText, SolutionSaves, TextFileError};

/// Returns a folder with the folder `Shop` for a solution, in which the file `notes.txt` holds "old", and the path of `Shop`.
///
/// # Errors
///
/// Returns why they could not be made.
fn folder_with_shop() -> io::Result<(TempDir, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let shop = folder.path().join("Shop");
    fs::create_dir_all(&shop)?;
    fs::write(shop.join("notes.txt"), "old")?;
    Ok((folder, shop))
}

/// Returns the names of everything in `folder`, in order, or nothing when it cannot be read.
fn names_in(folder: &Path) -> Vec<OsString> {
    let mut names: Vec<OsString> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name()).collect();
    names.sort();
    names
}

/// Covers FILECMD-044, SOLSTATE-002, SOLSTATE-003 and SOLSTATE-010.
#[test]
fn write_when_the_file_is_in_the_solution_should_make_the_hidden_folder_and_leave_nothing_in_it() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let saves = SolutionSaves::new(&shop.join("Shop.slnx"));

    // Act
    let written = saves.write(&shop.join("notes.txt"), "new", TextEncoding::Utf8);

    // Assert
    let hidden = shop.join(".rt");
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(shop.join("notes.txt")).ok().as_deref(), Some("new"));
    assert_eq!(names_in(&shop), [".rt", "notes.txt"]);
    assert_eq!(names_in(&hidden), [".gitignore", "saves"]);
    assert_eq!(names_in(&hidden.join("saves")), Vec::<OsString>::new());
    assert_eq!(fs::read_to_string(hidden.join(".gitignore")).ok().as_deref(), Some("*\n"));
    assert!(fs::metadata(&hidden).is_ok_and(|metadata| is_hidden_folder(&hidden, &metadata)));
}

/// Covers SOLSTATE-003.
#[test]
fn write_when_the_hidden_folder_is_there_should_change_nothing_in_it_but_what_is_missing() {
    for (case, ignore_file, expected) in [("the user's own", Some("state/\n"), "state/\n"), ("missing", None, "*\n")] {
        // Arrange
        let (_folder, shop) = folder_with_shop().expect("the files can be written");
        let hidden = shop.join(".rt");
        fs::create_dir_all(hidden.join("saves")).expect("the folder can be created");
        fs::write(hidden.join("other.json"), "{}").expect("the file can be written");
        if let Some(text) = ignore_file {
            fs::write(hidden.join(".gitignore"), text).expect("the file can be written");
        }

        // Act
        let written = SolutionSaves::new(&shop.join("Shop.slnx")).write(&shop.join("notes.txt"), "new", TextEncoding::Utf8);

        // Assert
        assert_eq!(written, Ok(()), "{case}");
        assert_eq!(fs::read_to_string(hidden.join(".gitignore")).ok().as_deref(), Some(expected), "{case}");
        assert_eq!(names_in(&hidden), [".gitignore", "other.json", "saves"], "{case}");
    }
}

/// Covers SOLSTATE-004 and FILECMD-044: a file elsewhere is no reason to make the folder.
#[test]
fn write_when_the_file_is_elsewhere_should_not_make_the_hidden_folder() {
    // Arrange
    let (folder, shop) = folder_with_shop().expect("the files can be written");
    let elsewhere = folder.path().join("elsewhere.txt");

    // Act
    let written = [SolutionSaves::new(&shop.join("Shop.slnx")), SolutionSaves::default()].map(|saves| saves.write(&elsewhere, "new", TextEncoding::Utf8));

    // Assert
    assert_eq!(written, [Ok(()), Ok(())]);
    assert_eq!(names_in(&shop), ["notes.txt"]);
    assert_eq!(names_in(folder.path()), ["Shop", "elsewhere.txt"]);
}

/// Covers SOLSTATE-009 and FILECMD-044.
#[test]
fn write_when_the_hidden_folder_is_a_link_should_save_and_make_nothing_behind_it() {
    // Arrange
    let (folder, shop) = folder_with_shop().expect("the files can be written");
    let private = folder.path().join("private");
    fs::create_dir_all(&private).expect("the folder can be created");
    link_folder(&private, &shop.join(".rt")).expect("the folder can be linked");

    // Act
    let written = SolutionSaves::new(&shop.join("Shop.slnx")).write(&shop.join("notes.txt"), "new", TextEncoding::Utf8);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(shop.join("notes.txt")).ok().as_deref(), Some("new"));
    assert_eq!(names_in(&private), Vec::<OsString>::new());
    assert_eq!(names_in(&shop), [".rt", "notes.txt"]);
}

#[test]
fn change_when_the_file_holds_another_text_should_leave_it_alone() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("notes.txt");
    let saves = SolutionSaves::new(&shop.join("Shop.slnx"));
    let expected = KnownText::of("another");

    // Act
    let changed = saves.change(&path, &[FileChange { expected: &expected, edits: &[] }]);

    // Assert
    assert_eq!(changed, Err(TextFileError::Changed { path: path.clone() }));
    assert_eq!(fs::read_to_string(path).ok().as_deref(), Some("old"));
    assert_eq!(names_in(&shop), ["notes.txt"]);
}

/// Covers ENCODING-022: the option was switched between finding the text and changing it, one way or the other.
#[test]
fn change_when_the_text_was_read_with_the_other_option_should_change_that_text() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("notes.txt");
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), true);
    let edits = [TextEdit::insert(ByteOffset::new(0), "x")];
    let cases = [(detection, "\u{c3}\u{a9}"), (detection.switched(), "\u{e9}"), (detection, "\u{e9}")];

    for (now, found) in cases {
        fs::write(&path, [0xC3, 0xA9]).expect("the file can be written");
        let saves = SolutionSaves::default().with_detection(now);
        let expected = KnownText::of(found);

        // Act
        let (checked, changed) = (saves.check(&path, &expected), saves.change(&path, &[FileChange { expected: &expected, edits: &edits }]));

        // Assert
        assert_eq!((checked, changed), (Ok(()), Ok(())), "{found}");
        assert_eq!(fs::read(&path).ok(), Some(vec![b'x', 0xC3, 0xA9]), "{found}");
    }
}

/// Covers ENCODING-011 and ENCODING-022: a file that is not open keeps its encoding, and stays as it was when the new text does not fit in it.
#[test]
fn change_when_the_file_is_in_the_code_page_should_keep_it_or_refuse() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("notes.txt");
    let saves = SolutionSaves::default().with_detection(EncodingDetection::new(TextEncoding::of_code_page(1252), true));
    let expected = KnownText::of("caf\u{e9}");
    let cases = [("\u{fc}", Ok(()), b"\xFCcaf\xE9".as_slice()), ("\u{4e2d}", Err("windows-1252 has no character '\u{4e2d}', which is in line 1"), b"caf\xE9")];

    for (inserted, outcome, bytes) in cases {
        fs::write(&path, b"caf\xE9").expect("the file can be written");
        let edits = [TextEdit::insert(ByteOffset::new(0), inserted)];

        // Act
        let changed = saves.change(&path, &[FileChange { expected: &expected, edits: &edits }]);

        // Assert
        assert_eq!(changed.map_err(|error| error.reason()), outcome.map_err(str::to_owned));
        assert_eq!(fs::read(&path).ok().as_deref(), Some(bytes));
    }
}
