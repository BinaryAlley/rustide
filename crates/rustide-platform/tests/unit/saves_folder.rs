//! Unit tests for [`SavesFolder`].

use std::{fs, path::PathBuf};

use rustide_testkit::link_folder;

use crate::{SavesFolder, saves_folder::place_below};

#[test]
fn is_usable_when_it_or_a_folder_above_it_is_a_link_should_return_false() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let root = folder.path().join("solution");
    for path in [root.join(".rt").join("saves"), folder.path().join("elsewhere").join("saves"), root.join("other")] {
        fs::create_dir_all(path).expect("the folder can be created");
    }
    link_folder(&folder.path().join("elsewhere"), &root.join("link")).expect("the folder can be linked");
    link_folder(&root.join("other"), &root.join(".rt").join("linked-saves")).expect("the folder can be linked");
    fs::write(root.join("file"), "").expect("the file can be written");
    let cases = [(".rt/saves", true), (".rt/missing", false), (".rt/linked-saves", false), ("link/saves", false), ("file", false)];

    for (place, expected) in cases {
        // Act
        let is_usable = SavesFolder::new(&root, &root.join(place)).is_usable();

        // Assert
        assert_eq!(is_usable, expected, "case: {place}");
    }
    assert!(!SavesFolder::new(&root, &folder.path().join("elsewhere")).is_usable());
}

#[test]
fn place_below_when_no_save_may_go_there_should_return_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let root = folder.path().join("solution");
    for path in [root.join(".git"), root.join("source").join(".rt"), folder.path().join("elsewhere")] {
        fs::create_dir_all(path).expect("the folder can be created");
    }
    link_folder(&folder.path().join("elsewhere"), &root.join("outwards")).expect("the folder can be linked");
    link_folder(&root.join("source"), &root.join("inwards")).expect("the folder can be linked");
    let in_source = || Some(PathBuf::from("source").join("notes.txt"));
    let cases = [
        ("source/notes.txt", in_source()),
        ("inwards/notes.txt", in_source()),
        ("source/../source/notes.txt", in_source()),
        (".gitignore", Some(PathBuf::from(".gitignore"))),
        (".rtf", Some(PathBuf::from(".rtf"))),
        ("", None),
        ("../elsewhere/notes.txt", None),
        ("outwards/notes.txt", None),
        (".git", None),
        (".GIT/hooks/post-checkout", None),
        ("source/.git", None),
        (".rt/saves/notes.txt", None),
        ("source/.RT/notes.txt", None),
        ("inwards/.rt/notes.txt", None),
    ];

    for (file, expected) in cases {
        // Act
        let place = place_below(&root, &root.join(file));

        // Assert
        assert_eq!(place, expected, "case: {file}");
    }
}
