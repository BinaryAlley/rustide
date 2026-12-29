//! Unit tests for [`rename_places`] and [`rename_changes`].

use std::env;

use rustide_host_protocol::{
    DocumentChange, FileEdits, FilePlaces, RenameConflict as ProtocolRenameConflict, RenameObstacle as ProtocolRenameObstacle, RenameOutcome,
    RenameOverloads as ProtocolRenameOverloads, RenamePlace as ProtocolRenamePlace, RenamePlaceKind as ProtocolRenamePlaceKind, RenamePlacesOutcome,
    RenameTypeFile as ProtocolRenameTypeFile, Utf16Offset,
};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, RenameChanges, RenameConflict, RenameObstacle, RenameOverloads, RenamePlace, RenamePlaceKind,
    RenamePlaces, RenameTypeFile, RenamedFile, RenamedSymbol, Utf16Place,
};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::{rename_changes, rename_places};

/// A text in which bytes and code units differ. The name `abc` is at the code units 4 to 7 and at the bytes 7 to 10.
const TEXT: &str = "é𝄞 abc";

/// The position that is asked about.
const POSITION: ByteOffset = ByteOffset::new(8);

/// Returns [`TEXT`] at version 4.
fn snapshot() -> TextSnapshot {
    TextSnapshot::new(TEXT, TextVersion::new(4))
}

/// Returns the path of the file `name` in the folder for temporary files.
fn path_of(name: &str) -> String {
    env::temp_dir().join(name).to_string_lossy().into_owned()
}

/// Returns the hash of a closed file.
fn hash() -> String {
    "0a".repeat(32)
}

/// Returns the places in the file `name` at the code units from the first to the second number of each pair.
fn places(name: &str, version: Option<u64>, text_hash: Option<String>, ranges: &[(u32, u32)]) -> FilePlaces {
    let place =
        |&(start, end): &(u32, u32)| ProtocolRenamePlace { start: Utf16Offset::new(start), end: Utf16Offset::new(end), kind: ProtocolRenamePlaceKind::Code };
    FilePlaces { path: path_of(name), version, text_hash, places: ranges.iter().map(place).collect() }
}

/// Returns the edits of the file `name` at the code units from the first to the second number of each pair.
fn edits(name: &str, version: Option<u64>, text_hash: Option<String>, ranges: &[(u32, u32)]) -> FileEdits {
    let edit = |&(start, end): &(u32, u32)| DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: "xyz".to_owned() };
    FileEdits { path: path_of(name), version, text_hash, edits: ranges.iter().map(edit).collect() }
}

/// Returns the answer that the name at the code units from `start` to `end` stands in `files`.
fn found(start: u32, end: u32, files: Vec<FilePlaces>) -> RenamePlacesOutcome {
    RenamePlacesOutcome::Found {
        name: "abc".to_owned(),
        start: Utf16Offset::new(start),
        end: Utf16Offset::new(end),
        overloads: ProtocolRenameOverloads::None,
        type_file: None,
        files,
    }
}

/// Returns the conflict in the file `name` at the code units from `start` to `end`.
fn conflict(name: &str, start: u32, end: u32) -> ProtocolRenameConflict {
    ProtocolRenameConflict { path: path_of(name), start: Utf16Offset::new(start), end: Utf16Offset::new(end) }
}

/// Returns the answer with `files` and `conflicts`.
const fn renamed(files: Vec<FileEdits>, conflicts: Vec<ProtocolRenameConflict>) -> RenameOutcome {
    RenameOutcome::Renamed { files, conflicts, has_more_conflicts: false }
}

/// Covers RENAME-027.
#[test]
fn rename_places_when_they_fit_the_text_should_take_over_all_files() {
    // Arrange
    let own = env::temp_dir().join("Shelf.cs");
    let outcome = found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(0, 1), (4, 7)]), places("Closed.cs", None, Some(hash()), &[(90, 93)])]);

    // Act
    let answer = rename_places(&own, (&snapshot(), POSITION), outcome);

    // Assert
    let place = |start, end| RenamePlace { range: Utf16Place::new(start)..Utf16Place::new(end), kind: RenamePlaceKind::Code };
    let files = vec![
        RenamedFile { path: own, text: ChangedText::Open(TextVersion::new(4)), places: vec![place(0, 1), place(4, 7)] },
        RenamedFile { path: env::temp_dir().join("Closed.cs"), text: ChangedText::Closed(hash()), places: vec![place(90, 93)] },
    ];
    let symbol =
        RenamedSymbol { name: "abc".to_owned(), range: ByteOffset::new(7)..ByteOffset::new(10), overloads: RenameOverloads::None, type_file: None, files };
    assert_eq!(answer, Ok(RenamePlaces::Found(symbol)));
}

/// Covers RENAME-009 and RENAME-027: what the host knows about the other methods of the same name comes along.
#[test]
fn rename_places_when_there_are_overloads_should_say_so() {
    let cases = [
        (ProtocolRenameOverloads::None, RenameOverloads::None),
        (ProtocolRenameOverloads::Optional, RenameOverloads::Optional),
        (ProtocolRenameOverloads::Always, RenameOverloads::Always),
    ];
    for (told, expected) in cases {
        // Arrange
        let mut outcome = found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(4, 7)])]);
        if let RenamePlacesOutcome::Found { overloads, .. } = &mut outcome {
            *overloads = told;
        }

        // Act
        let answer = rename_places(&env::temp_dir().join("Shelf.cs"), (&snapshot(), POSITION), outcome);

        // Assert
        assert!(matches!(&answer, Ok(RenamePlaces::Found(symbol)) if symbol.overloads == expected), "{told:?}: {answer:?}");
    }
}

/// Covers RENAME-027 and RENAME-037: whether the file has the name of the type comes along.
#[test]
fn rename_places_when_it_is_a_type_should_say_whether_its_file_has_the_name() {
    let cases = [
        (None, None),
        (Some(ProtocolRenameTypeFile::Same), Some(RenameTypeFile::Same)),
        (Some(ProtocolRenameTypeFile::Different), Some(RenameTypeFile::Different)),
    ];
    for (told, expected) in cases {
        // Arrange
        let mut outcome = found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(4, 7)])]);
        if let RenamePlacesOutcome::Found { type_file, .. } = &mut outcome {
            *type_file = told;
        }

        // Act
        let answer = rename_places(&env::temp_dir().join("Shelf.cs"), (&snapshot(), POSITION), outcome);

        // Assert
        assert!(matches!(&answer, Ok(RenamePlaces::Found(symbol)) if symbol.type_file == expected), "{told:?}: {answer:?}");
    }
}

/// Covers RENAME-033: places of which something cannot be right are not used at all.
#[test]
fn rename_places_when_something_in_them_cannot_be_right_should_refuse_all_of_them() {
    let own = || places("Shelf.cs", Some(4), None, &[(4, 7)]);
    let closed = |ranges: &[(u32, u32)]| places("Closed.cs", None, Some(hash()), ranges);
    let relative = FilePlaces { path: "Closed.cs".to_owned(), ..closed(&[(0, 3)]) };
    let many = (0..100_001).map(|start| (start, start + 1)).collect::<Vec<_>>();
    let many_files = (0..10_001).map(|number| places(&format!("{number}.cs"), None, Some(hash()), &[(0, 3)])).collect();
    let cases = [
        ("a relative path", found(4, 7, vec![own(), relative])),
        ("a file twice", found(4, 7, vec![own(), own()])),
        ("both a version and a hash", found(4, 7, vec![own(), places("Closed.cs", Some(1), Some(hash()), &[(0, 3)])])),
        ("neither a version nor a hash", found(4, 7, vec![own(), places("Closed.cs", None, None, &[(0, 3)])])),
        ("no hash", found(4, 7, vec![own(), places("Closed.cs", None, Some("0A".repeat(32)), &[(0, 3)])])),
        ("another version", found(4, 7, vec![places("Shelf.cs", Some(3), None, &[(4, 7)])])),
        ("a hash for the document", found(4, 7, vec![places("Shelf.cs", None, Some(hash()), &[(4, 7)])])),
        ("a place outside the text", found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(4, 7), (7, 8)])])),
        ("a place inside a character", found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(1, 2), (4, 7)])])),
        ("overlapping places", found(4, 7, vec![own(), closed(&[(0, 3), (2, 5)])])),
        ("places out of order", found(4, 7, vec![own(), closed(&[(6, 9), (0, 3)])])),
        ("an end before the start", found(4, 7, vec![own(), closed(&[(3, 1)])])),
        ("an empty place", found(4, 7, vec![own(), closed(&[(3, 3)])])),
        ("no own place", found(4, 7, vec![places("Shelf.cs", Some(4), None, &[(0, 1)])])),
        ("not the document", found(4, 7, vec![closed(&[(4, 7)])])),
        ("a name elsewhere", found(0, 1, vec![places("Shelf.cs", Some(4), None, &[(0, 1)])])),
        ("too many places", found(4, 7, vec![own(), closed(&many)])),
        ("too many files", found(4, 7, many_files)),
        ("a library without a name", RenamePlacesOutcome::NotRenamable { reason: ProtocolRenameObstacle::Library, name: None }),
    ];
    for (case, outcome) in cases {
        // Act
        let answer = rename_places(&env::temp_dir().join("Shelf.cs"), (&snapshot(), POSITION), outcome);

        // Assert
        assert!(matches!(answer, Err(LanguageServiceError::Failed { .. })), "case: {case}, answer: {answer:?}");
    }
}

/// Covers RENAME-027.
#[test]
fn rename_places_when_there_are_none_should_say_why() {
    let library = RenamePlacesOutcome::NotRenamable { reason: ProtocolRenameObstacle::Library, name: Some("Trim".to_owned()) };
    let cases = [
        (RenamePlacesOutcome::NotRenamable { reason: ProtocolRenameObstacle::NoName, name: None }, Ok(RenamePlaces::NotRenamable(RenameObstacle::NoName))),
        (library, Ok(RenamePlaces::NotRenamable(RenameObstacle::Library("Trim".to_owned())))),
        (RenamePlacesOutcome::TooMany {}, Ok(RenamePlaces::TooMany)),
        (RenamePlacesOutcome::Cancelled {}, Err(LanguageServiceError::Outdated)),
        (RenamePlacesOutcome::Failed { message: "broken".to_owned() }, Err(LanguageServiceError::Failed { message: "broken".to_owned() })),
    ];
    for (outcome, expected) in cases {
        // Act
        let answer = rename_places(&env::temp_dir().join("Shelf.cs"), (&snapshot(), POSITION), outcome.clone());

        // Assert
        assert_eq!(answer, expected, "{outcome:?}");
    }
}

/// Covers RENAME-029.
#[test]
fn rename_changes_when_they_fit_the_text_should_take_over_files_and_conflicts() {
    // Arrange
    let own = env::temp_dir().join("Shelf.cs");
    let files = vec![edits("Shelf.cs", Some(4), None, &[(4, 7)]), edits("Closed.cs", None, Some(hash()), &[(90, 93)])];
    let outcome = RenameOutcome::Renamed { files, conflicts: vec![conflict("Closed.cs", 5, 8), conflict("Shelf.cs", 0, 1)], has_more_conflicts: true };

    // Act
    let answer = rename_changes(&own, &snapshot(), outcome);

    // Assert
    let changed = |start, end| ChangedPlace { range: Utf16Place::new(start)..Utf16Place::new(end), text: "xyz".to_owned() };
    let conflict = |path, start, end| RenameConflict { path, range: Utf16Place::new(start)..Utf16Place::new(end) };
    let closed = env::temp_dir().join("Closed.cs");
    let expected = RenameChanges::Renamed {
        files: vec![
            ChangedFile { path: own.clone(), text: ChangedText::Open(TextVersion::new(4)), edits: vec![changed(4, 7)] },
            ChangedFile { path: closed.clone(), text: ChangedText::Closed(hash()), edits: vec![changed(90, 93)] },
        ],
        conflicts: vec![conflict(closed, 5, 8), conflict(own, 0, 1)],
        has_more_conflicts: true,
    };
    assert_eq!(answer, Ok(expected));
}

/// Covers RENAME-033: edits of which something cannot be right are not used at all. What is checked in every answer with edits is tested with the quick
/// actions.
#[test]
fn rename_changes_when_something_in_them_cannot_be_right_should_refuse_all_of_them() {
    let own = || vec![edits("Shelf.cs", Some(4), None, &[(4, 7)])];
    let relative = ProtocolRenameConflict { path: "Shelf.cs".to_owned(), ..conflict("Shelf.cs", 0, 1) };
    let cases = [
        ("another version", renamed(vec![edits("Shelf.cs", Some(5), None, &[(4, 7)])], Vec::new())),
        ("overlapping edits", renamed(vec![edits("Closed.cs", None, Some(hash()), &[(0, 3), (2, 5)])], Vec::new())),
        ("a conflict with a relative path", renamed(own(), vec![relative])),
        ("a conflict outside the text", renamed(own(), vec![conflict("Shelf.cs", 6, 9)])),
        ("a conflict that ends before it starts", renamed(own(), vec![conflict("Closed.cs", 6, 2)])),
        ("too many conflicts", renamed(own(), vec![conflict("Closed.cs", 0, 1); 1_001])),
        ("a library without a name", RenameOutcome::NotRenamable { reason: ProtocolRenameObstacle::Library, name: None }),
    ];
    for (case, outcome) in cases {
        // Act
        let answer = rename_changes(&env::temp_dir().join("Shelf.cs"), &snapshot(), outcome);

        // Assert
        assert!(matches!(answer, Err(LanguageServiceError::Failed { .. })), "case: {case}, answer: {answer:?}");
    }
}

/// Covers RENAME-029.
#[test]
fn rename_changes_when_there_are_none_should_say_why() {
    let cases = [
        (RenameOutcome::InvalidName {}, Ok(RenameChanges::InvalidName)),
        (RenameOutcome::NotRenamable { reason: ProtocolRenameObstacle::NoName, name: None }, Ok(RenameChanges::NotRenamable(RenameObstacle::NoName))),
        (RenameOutcome::TooMany {}, Ok(RenameChanges::TooMany)),
        (RenameOutcome::Cancelled {}, Err(LanguageServiceError::Outdated)),
        (RenameOutcome::Failed { message: "broken".to_owned() }, Err(LanguageServiceError::Failed { message: "broken".to_owned() })),
    ];
    for (outcome, expected) in cases {
        // Act
        let answer = rename_changes(&env::temp_dir().join("Shelf.cs"), &snapshot(), outcome.clone());

        // Assert
        assert_eq!(answer, expected, "{outcome:?}");
    }
}
