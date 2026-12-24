//! Unit tests for the hidden folder beside a solution file (ADR 0007).

use std::{fs, io::ErrorKind, path::Path};

use rustide_platform::is_hidden_folder;
use rustide_testkit::link_folder;

use crate::hidden_folder::{EntryKind, HIDDEN_FOLDER_NAME, IGNORE_FILE_NAME, entry_kind, hidden_folder_in, in_the_way, prepare_hidden_folder};

/// Covers SOLSTATE-002 and SOLSTATE-003, also when the folder is there already.
#[test]
fn prepare_hidden_folder_when_called_again_should_have_made_every_folder_and_keep_what_is_there() {
    // Arrange
    let solution_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let hidden = hidden_folder_in(solution_folder.path());

    // Act
    let first = prepare_hidden_folder(solution_folder.path(), &Path::new("Shop.slnx").join("builds"));
    fs::write(hidden.join(IGNORE_FILE_NAME), "mine").expect("the file can be written");
    let second = prepare_hidden_folder(solution_folder.path(), &Path::new("Shop.slnx").join("builds"));

    // Assert
    assert!(first.is_ok() && second.is_ok(), "{first:?}, {second:?}");
    assert!(hidden.join("Shop.slnx").join("builds").is_dir());
    assert!(is_hidden_folder(&hidden, &fs::metadata(&hidden).expect("the folder was made")));
    assert_eq!(fs::read_to_string(hidden.join(IGNORE_FILE_NAME)).ok().as_deref(), Some("mine"));
}

/// Covers SOLSTATE-008 and SOLSTATE-009.
#[test]
fn prepare_hidden_folder_when_a_folder_cannot_be_used_should_fail_and_make_nothing_elsewhere() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let [gone, linked, taken, elsewhere] = ["gone", "linked", "taken", "elsewhere"].map(|name| root.path().join(name));
    for folder in [&linked, &taken, &elsewhere] {
        fs::create_dir_all(folder).expect("the folder can be created");
    }
    link_folder(&elsewhere, &linked.join(HIDDEN_FOLDER_NAME)).expect("the link can be made");
    fs::write(taken.join(HIDDEN_FOLDER_NAME), "mine").expect("the file can be written");

    // Act
    let results = [&gone, &linked, &taken].map(|folder| prepare_hidden_folder(folder, Path::new("saves")));

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
    assert!(!gone.exists(), "a solution's folder that is gone is not made again");
    assert_eq!(fs::read_dir(&elsewhere).map(Iterator::count).ok(), Some(0), "nothing is made behind the link");
    assert_eq!(fs::read_to_string(taken.join(HIDDEN_FOLDER_NAME)).ok().as_deref(), Some("mine"));
}

#[test]
fn entry_kind_when_called_should_tell_folders_files_links_and_nothing_apart() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let [folder, file, link, missing] = ["folder", "file", "link", "missing"].map(|name| root.path().join(name));
    fs::create_dir_all(&folder).expect("the folder can be created");
    fs::write(&file, "").expect("the file can be written");
    link_folder(&folder, &link).expect("the link can be made");

    // Act
    let kinds = [&folder, &file, &link, &missing].map(|path| entry_kind(path).expect("the disk can be read"));

    // Assert
    assert_eq!(kinds, [Some(EntryKind::Folder), Some(EntryKind::File), Some(EntryKind::Other), None]);
}

#[test]
fn in_the_way_when_called_should_name_the_place() {
    // Act
    let error = in_the_way(Path::new("Shop.slnx"));

    // Assert
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert!(error.to_string().contains("Shop.slnx"), "{error}");
}
