//! Unit tests for [`MergedWalks`].

use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_platform::normalize_lexically;
use tempfile::TempDir;

use crate::{
    file_to_search::TextSource, file_type_filter::FileTypeFilter, file_types::FileTypes, folder_walk::FolderWalk, merged_walks::MergedWalks, path_key::PathKey,
};

/// Returns the way through `folders` of `root` to the files of the default types.
fn walk(root: &Path, folders: &[&str], is_stopped: &Arc<AtomicBool>) -> MergedWalks {
    let of_folder = |name: &&str| {
        let folder = normalize_lexically(&root.join(name));
        let types = FileTypeFilter::new(&FileTypes::DEFAULT, Some(PathKey::new(&folder)));
        FolderWalk::new(folder, types, Arc::clone(is_stopped))
    };
    MergedWalks::new(folders.iter().map(of_folder).collect())
}

/// Returns a folder with files in several others.
fn files() -> TempDir {
    let root = TempDir::new().expect("a temporary folder can be created");
    for file in ["a/1.txt", "a/bin/2.txt", "a/c/3.txt", "a/z.txt", "b/4.txt"] {
        let path = root.path().join(file);
        fs::create_dir_all(path.parent().expect("the file is in a folder")).expect("the folder can be created");
        fs::write(path, "").expect("the file can be written");
    }
    root
}

/// Covers FINDFILES-041, FINDFILES-076 and FINDFILES-081: the files come in the order of the paths and each once, however the folders lie, also those in a
/// named folder that the file types leave out of another one.
#[test]
fn next_when_folders_lie_in_each_other_should_give_each_file_once_in_order() {
    // Arrange
    let root = files();
    let cases: [(&[&str], &[&str]); 5] = [
        (&[], &[]),
        (&["b", "a"], &["a/1.txt", "a/c/3.txt", "a/z.txt", "b/4.txt"]),
        (&["a/c", "a", "a/c"], &["a/1.txt", "a/c/3.txt", "a/z.txt"]),
        (&["a", "a/bin"], &["a/1.txt", "a/bin/2.txt", "a/c/3.txt", "a/z.txt"]),
        (&["a/bin", "b"], &["a/bin/2.txt", "b/4.txt"]),
    ];

    for (folders, expected) in cases {
        // Act
        let base = normalize_lexically(root.path());
        let found: Vec<String> = walk(root.path(), folders, &Arc::default())
            .map(|file| file.path.strip_prefix(&base).map_or_default(|path| path.display().to_string().replace('\\', "/")))
            .collect();

        // Assert
        assert_eq!(found, expected, "{folders:?}");
    }
}

/// Covers FINDFILES-018 and FINDFILES-021: a folder that is gone counts as unread beside the others, and nothing comes once nobody needs the files.
#[test]
fn next_when_a_folder_is_gone_or_the_search_is_stopped_should_say_so_or_end() {
    // Arrange
    let root = files();

    // Act
    let found: Vec<_> = walk(root.path(), &["b", "gone"], &Arc::default()).collect();
    let stopped = walk(root.path(), &["a", "b"], &Arc::new(AtomicBool::new(true))).count();

    // Assert
    let are_closed: Vec<bool> = found.iter().map(|file| matches!(file.source, TextSource::Closed(_))).collect();
    assert_eq!((are_closed, stopped), (vec![false, true], 0));
}

/// Covers FINDFILES-018 and FINDFILES-041: each file comes once, so two files do not count as one because their names have the same small letters. The disk
/// tells the two kinds of a sharp s apart, also where it does not tell capitals from small letters.
#[test]
fn next_when_two_files_differ_in_a_letter_with_the_same_small_one_should_give_both() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    for name in ["Ma\u{df}.txt", "Ma\u{1e9e}.txt"] {
        fs::write(root.path().join(name), "").expect("the file can be written");
    }
    let file_count = fs::read_dir(root.path()).expect("the folder can be read").count();

    // Act
    let found_count = walk(root.path(), &["."], &Arc::default()).count();

    // Assert
    assert_eq!(found_count, file_count);
}
