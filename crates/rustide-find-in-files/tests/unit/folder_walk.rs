//! Unit tests for [`FolderWalk`].

use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::normalize_lexically;
use tempfile::TempDir;

use crate::{file_to_search::TextSource, file_type_filter::FileTypeFilter, file_types::FileTypes, folder_walk::FolderWalk, path_key::PathKey};

/// Returns the walk through `folder` to the files of the default types.
fn walk(folder: &Path) -> FolderWalk {
    let types = FileTypeFilter::new(&FileTypes::DEFAULT, Some(PathKey::new(&normalize_lexically(folder))));
    FolderWalk::new(folder.to_path_buf(), types, Arc::default())
}

/// Covers FINDFILES-018 and FINDFILES-041: folders are gone through in the order of the paths, and without those that are left out.
#[test]
fn next_when_folders_and_files_mix_should_give_the_files_in_the_order_of_their_paths() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    for file in ["b.txt", "a/z.txt", "A.txt", "a b/y.txt", "a/BIN/x.txt", "a/obj/x.txt", ".git/x.txt", ".gitignore", "c/d/e.txt"] {
        let path = root.path().join(file);
        fs::create_dir_all(path.parent().expect("the file is in a folder")).expect("the folder can be created");
        fs::write(path, "").expect("the file can be written");
    }

    // Act
    let walked: Vec<String> =
        walk(root.path()).map(|file| file.path.strip_prefix(root.path()).map_or_default(|path| path.display().to_string().replace('\\', "/"))).collect();

    // Assert
    assert_eq!(walked, [".gitignore", "a/z.txt", "a b/y.txt", "A.txt", "b.txt", "c/d/e.txt"]);
}

/// Covers SOLSTATE-002: nothing in a folder named `.rt` is searched, whether the walk comes to it or begins in it.
#[test]
fn next_when_a_folder_belongs_to_rustide_should_leave_it_out() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let saves = root.path().join(".rt").join("saves");
    fs::create_dir_all(&saves).expect("the folder can be created");
    for path in [root.path().join("a.txt"), root.path().join(".rt").join("b.txt"), saves.join("c.txt")] {
        fs::write(path, "").expect("the file can be written");
    }

    for (folder, expected) in [(root.path().to_path_buf(), 1), (root.path().join(".rt"), 0), (saves, 0)] {
        // Act
        let count = walk(&folder).count();

        // Assert
        assert_eq!(count, expected, "{}", folder.display());
    }
}

/// Covers FINDFILES-018: what a folder holds that cannot be read was not searched, so it is not passed over in silence.
#[test]
fn next_when_the_folder_cannot_be_read_should_give_it_as_unread() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let gone = root.path().join("gone");

    // Act
    let walked: Vec<_> = walk(&gone).collect();

    // Assert
    assert_eq!(walked.len(), 1);
    assert_eq!(walked[0].path, gone);
    assert!(matches!(&walked[0].source, TextSource::Closed(reason) if !reason.is_empty()));
}

/// Covers FINDFILES-021 and FINDFILES-070: a walk to files that no folder has ends when nobody needs them any more.
#[test]
fn next_when_it_is_stopped_should_look_into_no_more_folders() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    fs::write(root.path().join("a.txt"), "").expect("the file can be written");
    let is_stopped = Arc::new(AtomicBool::new(false));
    let types = || FileTypeFilter::new(&FileTypes::ALL_FILES, None);
    let mut running = FolderWalk::new(root.path().to_path_buf(), types(), Arc::clone(&is_stopped));
    let found = running.next().is_some();

    // Act
    is_stopped.store(true, Ordering::Relaxed);
    let mut stopped = FolderWalk::new(root.path().to_path_buf(), types(), Arc::clone(&is_stopped));

    // Assert
    assert!(found);
    assert!(stopped.next().is_none());
}

/// Covers FINDFILES-010: without the folders below only the files come that lie right in the folder.
#[test]
fn with_subfolders_when_they_are_left_out_should_give_only_the_files_of_the_folder() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("a/b")).expect("the folders can be created");
    for file in ["one.txt", "a/two.txt", "a/b/three.txt"] {
        fs::write(root.path().join(file), "").expect("the file can be written");
    }

    // Act
    let counts = [true, false].map(|has_subfolders| walk(root.path()).with_subfolders(has_subfolders).count());

    // Assert
    assert_eq!(counts, [3, 1]);
}

/// Covers FINDFILES-041: the files come in the order of their keys, by which Find Next and the results look them up, also when two folders have the same name
/// in small letters, such as `Docs` and `docs` on Linux. The two kinds of a sharp s are such names on every system.
#[test]
fn next_when_two_folders_have_the_same_small_letters_should_give_the_files_in_the_order_of_their_keys() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    for folder in ["Ma\u{df}", "Ma\u{1e9e}"] {
        let path = root.path().join(folder);
        fs::create_dir_all(&path).expect("the folder can be created");
        for name in ["b.txt", "z.txt"] {
            fs::write(path.join(name), "").expect("the file can be written");
        }
    }

    // Act
    let keys: Vec<PathKey> = walk(root.path()).map(|file| file.key).collect();

    // Assert
    assert_eq!(keys.len(), 4);
    assert!(keys.is_sorted(), "{keys:?}");
}
