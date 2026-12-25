//! Unit tests for [`SolutionSaves`].

use std::{
    cell::RefCell,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::is_hidden_folder;
use rustide_testkit::link_folder;
use rustide_text::{ByteOffset, EncodingDetection, TextEdit, TextEncoding};
use tempfile::TempDir;

use crate::{EvaluationCause, EvaluationGate, EvaluationWork, FileChange, FileFingerprint, FileSave, KnownText, SolutionSaves, TextFile, TextFileError};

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

/// Covers OUTSIDE-040 and OUTSIDE-025: a file is written while it holds a content that is known, left alone when it holds another one, and not written when it
/// holds the text already.
#[test]
fn save_when_the_file_is_there_should_write_over_a_known_content_only() {
    let (base, decided, new) = (FileFingerprint::of(b"old"), FileFingerprint::of(b"theirs"), FileFingerprint::of(b"new"));
    for (case, present, known, outcome, after) in [
        ("the base", "old", vec![base], FileSave::Saved(new), "new"),
        ("another version", "theirs", vec![base], FileSave::Changed(decided), "theirs"),
        ("the version that was decided about", "theirs", vec![base, decided], FileSave::Saved(new), "new"),
        ("nothing is known", "old", Vec::new(), FileSave::Changed(base), "old"),
        ("the text itself", "new", Vec::new(), FileSave::Saved(new), "new"),
    ] {
        // Arrange
        let (_folder, shop) = folder_with_shop().expect("the files can be written");
        let path = shop.join("notes.txt");
        fs::write(&path, present).expect("the file can be written");

        // Act
        let saved = SolutionSaves::new(&shop.join("Shop.slnx")).save(&path, ("new", TextEncoding::Utf8), &known);

        // Assert
        assert_eq!(saved, Ok(outcome), "{case}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(after), "{case}");
    }
}

/// Covers FILECMD-052: right before a file is put in place it is asked whether that is still allowed, and whether a file is replaced is told. After a refusal
/// everything is as it was, also when the file holds the text already.
#[test]
fn save_if_allowed_when_it_is_refused_at_the_end_should_change_nothing_and_say_why() {
    let old = FileFingerprint::of(b"old");
    for (present, is_replacing, saved) in [(None, false, "new"), (Some("old"), true, "new"), (Some("new"), false, "new")] {
        for is_allowed in [true, false] {
            // Arrange
            let (_folder, shop) = folder_with_shop().expect("the files can be written");
            let path = shop.join("b.txt");
            if let Some(text) = present {
                fs::write(&path, text).expect("the file can be written");
            }
            let asked = RefCell::new(Vec::new());
            let check = |replacing: bool| {
                asked.borrow_mut().push(replacing);
                if is_allowed { Ok(()) } else { Err("switched off".to_owned()) }
            };

            // Act
            let outcome = SolutionSaves::new(&shop.join("Shop.slnx")).save_if_allowed(&path, ("new", TextEncoding::Utf8), &[old], &check);

            // Assert
            let refusal = TextFileError::Unwritable { path: path.clone(), reason: "switched off".to_owned() };
            let (expected, text) = if is_allowed { (Ok(FileSave::Saved(FileFingerprint::of(b"new"))), Some(saved)) } else { (Err(refusal), present) };
            assert_eq!(outcome, expected, "{present:?}, {is_allowed}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), text, "{present:?}, {is_allowed}");
            assert_eq!(asked.into_inner(), [is_replacing], "{present:?}, {is_allowed}");
            assert_eq!(names_in(&shop.join(".rt").join("saves")), Vec::<OsString>::new(), "{present:?}, {is_allowed}");
        }
    }
}

/// Covers OUTSIDE-040 for a file that another program makes while a new one is on its way: it is not written over, since nobody knew of it.
#[test]
fn save_if_allowed_when_a_file_appears_at_the_end_should_leave_it_alone() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("b.txt");
    let check = |_: bool| fs::write(&path, "theirs").map_err(|error| error.to_string());

    // Act
    let outcome = SolutionSaves::new(&shop.join("Shop.slnx")).save_if_allowed(&path, ("new", TextEncoding::Utf8), &[], &check);

    // Assert
    assert_eq!(outcome, Ok(FileSave::Changed(FileFingerprint::of(b"theirs"))));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("theirs"));
}

/// Covers OUTSIDE-031: a file that is gone is written again with its folders, whatever is known of it.
#[test]
fn save_when_the_file_is_gone_should_write_it_again_with_its_folders() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("docs").join("old").join("notes.txt");

    // Act
    let saved = SolutionSaves::new(&shop.join("Shop.slnx")).save(&path, ("new", TextEncoding::Utf8), &[]);

    // Assert
    assert_eq!(saved, Ok(FileSave::Saved(FileFingerprint::of(b"new"))));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"));
}

/// Covers OUTSIDE-040: a folder in the place of the file cannot be read, so nothing is written, and an encoding that lacks a character writes nothing either.
#[test]
fn save_when_the_file_cannot_be_read_or_the_text_not_encoded_should_say_why_and_change_nothing() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let in_the_way = shop.join("in-the-way.txt");
    fs::create_dir_all(&in_the_way).expect("the folder can be created");
    let saves = SolutionSaves::new(&shop.join("Shop.slnx"));

    // Act
    let unreadable = saves.save(&in_the_way, ("new", TextEncoding::Utf8), &[]);
    let not_encoded = saves.save(&shop.join("notes.txt"), ("\u{4e2d}", TextEncoding::of_code_page(1252)), &[FileFingerprint::of(b"old")]);

    // Assert
    assert!(matches!(&unreadable, Err(TextFileError::Unreadable { path, .. }) if *path == in_the_way), "{unreadable:?}");
    assert!(in_the_way.is_dir());
    assert!(matches!(not_encoded, Err(TextFileError::Unwritable { .. })), "{not_encoded:?}");
    assert_eq!(fs::read_to_string(shop.join("notes.txt")).ok().as_deref(), Some("old"));
}

/// Covers OUTSIDE-040: what a file held when it was read is known by its mark when it is saved.
#[test]
fn read_marked_when_the_file_is_saved_afterwards_should_give_the_mark_that_it_is_known_by() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let path = shop.join("notes.txt");

    // Act
    let (file, mark) = TextFile::read_marked(&path, EncodingDetection::default()).expect("the file can be read");
    let saved = SolutionSaves::default().save(&path, ("new", file.encoding), &[mark]);

    // Assert
    assert_eq!((file.text.as_str(), saved), ("old", Ok(FileSave::Saved(FileFingerprint::of(b"new")))));
}

/// Covers MCPOPTIONS-061: what an agent has written counts, however the file is written, and what a person has written does not.
#[test]
fn for_an_agent_when_a_build_file_is_written_should_note_it_at_the_gate() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let project = shop.join("App.csproj");
    let plain = SolutionSaves::new(&shop.join("Shop.slnx"));
    plain.write(&project, "<Project />", TextEncoding::Utf8).expect("the project can be written");
    let expected = KnownText::of("<Project />");
    let edits = [TextEdit::insert(ByteOffset::new(0), " ")];
    let is_noted = |write: &dyn Fn(&SolutionSaves) -> Result<(), TextFileError>| {
        let gate = EvaluationGate::default();
        let written = write(&plain.clone().for_an_agent(gate.clone()));
        (written, gate.decide(EvaluationCause::Rustide, EvaluationWork::Load).is_err())
    };

    // Act
    let changed = is_noted(&|saves| saves.change(&project, &[FileChange { expected: &expected, edits: &edits }]));
    let written = is_noted(&|saves| saves.write(&project, "<Project />", TextEncoding::Utf8));
    let source = is_noted(&|saves| saves.write(&shop.join("notes.txt"), "new", TextEncoding::Utf8));

    // Assert
    assert_eq!((changed, written, source), ((Ok(()), true), (Ok(()), true), (Ok(()), false)));
}

/// Covers REFS-008 and FILEOP-090: only a file that still holds the text gets the new one, and one that would not change is not written.
#[test]
fn replace_text_when_the_file_holds_the_text_should_write_the_new_one_and_otherwise_leave_it_alone() {
    // Arrange
    let (_folder, shop) = folder_with_shop().expect("the files can be written");
    let saves = SolutionSaves::new(&shop.join("Shop.slnx"));
    let path = shop.join("notes.txt");

    // Act
    let unchanged = saves.replace_text(&path, "old", "old");
    let hidden_folder_after_nothing = shop.join(".rt").exists();
    let changed = saves.replace_text(&path, "old", "new");
    let refused = saves.replace_text(&path, "old", "newer");

    // Assert
    assert_eq!((unchanged, hidden_folder_after_nothing, changed), (Ok(()), false, Ok(())));
    assert_eq!(refused, Err(TextFileError::Changed { path: path.clone() }));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"));
}
