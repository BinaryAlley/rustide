//! Unit tests for [`SnapshotFolder`] and [`delete_leftovers`].

use std::{fs, io};

use rustide_platform::HeldFolder;
use rustide_testkit::link_folder;
use tempfile::TempDir;

use crate::snapshot_folder::{SnapshotFolder, delete_leftovers};

/// Creates a temporary folder.
fn parent() -> TempDir {
    TempDir::new().expect("a temporary folder can be created")
}

/// Covers MEMPROF-100: the file is in a new folder that goes with it.
#[test]
fn create_in_when_dropped_should_leave_nothing_behind() {
    // Arrange
    let parent = parent();
    let first = SnapshotFolder::create_in(parent.path()).expect("a folder can be created");
    let second = SnapshotFolder::create_in(parent.path()).expect("another folder can be created");
    fs::write(first.heap_file(), "told").expect("the file can be written");

    // Act
    let heap_files = (first.heap_file(), second.heap_file());
    let count = fs::read_dir(parent.path()).map(Iterator::count).ok();
    drop((first, second));

    // Assert
    assert_ne!(heap_files.0, heap_files.1);
    assert_eq!(count, Some(2));
    assert_eq!(fs::read_dir(parent.path()).map(Iterator::count).ok(), Some(0));
}

/// Covers MEMPROF-100 and MEMPROF-106: a dump and what was read from it go with the folder, and what a crash has left of them goes at the next start.
#[test]
fn dump_file_when_the_folder_is_dropped_or_left_should_be_deleted() {
    // Arrange
    let parent = parent();
    let folder = SnapshotFolder::create_in(parent.path()).expect("a folder can be created");
    let files = [folder.heap_file(), folder.dump_file(), folder.contents_file(), folder.layouts_file()];
    let left = parent.path().join("rustide-heap-snapshot-1-0");
    fs::create_dir_all(&left).expect("a folder can be created");
    for file in &files {
        fs::write(file, "secret").expect("a file can be written");
        fs::write(left.join(file.file_name().expect("the file has a name")), "secret").expect("a file can be written");
    }

    // Act
    delete_leftovers(parent.path());
    let deletion = folder.delete_dump();
    let after_the_deletion = files.each_ref().map(|file| file.exists());
    drop(folder);

    // Assert
    assert!(!left.exists());
    deletion.expect("the dump can be deleted");
    assert_eq!(after_the_deletion, [true, false, true, true]);
    assert_eq!(fs::read_dir(parent.path()).map(Iterator::count).ok(), Some(0));
}

#[test]
fn create_in_when_the_parent_is_missing_should_fail() {
    // Arrange
    let parent = parent();

    // Act
    let result = SnapshotFolder::create_in(&parent.path().join("missing"));

    // Assert
    assert_eq!(result.err().map(|error| error.kind()), Some(io::ErrorKind::NotFound));
}

/// Covers MEMPROF-100: what a crash has left goes, and everything else stays.
#[test]
fn delete_leftovers_when_there_are_other_things_should_delete_only_what_nobody_uses() {
    // Arrange
    let parent = parent();
    let at = |name: &str| parent.path().join(name);
    let write = |folder: &str, file: &str| {
        fs::create_dir_all(at(folder)).expect("a folder can be created");
        fs::write(at(folder).join(file), "left").expect("a file can be written");
    };
    write("rustide-heap-snapshot-1-0", "in-use.lock");
    write("rustide-heap-snapshot-1-0", "told.heap");
    fs::create_dir_all(at("rustide-heap-snapshot-1-1")).expect("a folder can be created");
    write("rustide-heap-snapshot-1-2", "of-somebody-else.txt");
    write("rustide-heap-snapshot-", "told.heap");
    write("rustide-heap-snapshot-1-x", "told.heap");
    write("rustide-heap-snapshot-1", "told.heap");
    write("something", "told.heap");
    write("outside", "told.heap");
    fs::write(at("rustide-heap-snapshot-3-0"), "a file").expect("a file can be written");
    let has_link = link_folder(&at("outside"), &at("rustide-heap-snapshot-4-0")).is_ok();
    let used = SnapshotFolder::create_in(parent.path()).expect("a folder can be created");
    fs::write(used.heap_file(), "used").expect("a file can be written");

    // Act
    delete_leftovers(parent.path());

    // Assert
    assert!(!at("rustide-heap-snapshot-1-0").exists() && !at("rustide-heap-snapshot-1-1").exists());
    assert!(used.heap_file().exists());
    assert!(at("rustide-heap-snapshot-1-2/of-somebody-else.txt").exists());
    for kept in ["rustide-heap-snapshot-", "rustide-heap-snapshot-1-x", "rustide-heap-snapshot-1", "something", "outside"] {
        assert!(at(kept).join("told.heap").exists(), "{kept}");
    }
    assert!(at("rustide-heap-snapshot-3-0").is_file());
    assert!(!has_link || at("rustide-heap-snapshot-4-0").exists());
}

/// Covers MEMPROF-100: a folder of which nobody can tell whether it is in use counts as in use, as one with copies of unsaved changes does.
#[test]
fn delete_leftovers_when_nobody_can_tell_whether_a_folder_is_used_should_leave_it() {
    // Arrange
    let parent = parent();
    let folder = parent.path().join("rustide-heap-snapshot-1-0");
    fs::create_dir_all(folder.join(HeldFolder::LOCK_FILE_NAME)).expect("a folder can be created");
    fs::write(folder.join("told.heap"), "told").expect("a file can be written");

    // Act
    delete_leftovers(parent.path());

    // Assert
    assert!(folder.join("told.heap").exists());
}

#[test]
fn delete_leftovers_when_the_folder_is_missing_should_do_nothing() {
    // Arrange
    let parent = parent();

    // Act
    delete_leftovers(&parent.path().join("missing"));

    // Assert
    assert_eq!(fs::read_dir(parent.path()).map(Iterator::count).ok(), Some(0));
}
