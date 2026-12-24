//! Unit tests for [`FolderLock`] (ADR 0004).

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

use crate::folder_lock::FolderLock;

/// The name of the lock file in these tests.
const LOCK_FILE_NAME: &str = "settings.lock";

#[test]
fn take_when_the_lock_is_given_up_should_leave_nothing_behind() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join(LOCK_FILE_NAME);

    // Act
    let lock = FolderLock::take(folder.path(), LOCK_FILE_NAME).expect("nobody holds the lock");

    // Assert
    let was_there = path.exists();
    drop(lock);
    assert!(was_there);
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(0));
}

/// A process that ends while it holds the lock leaves its file, which is empty.
#[test]
fn take_when_a_crash_left_the_lock_file_should_take_it_over() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join(LOCK_FILE_NAME), "").expect("the file can be written");

    // Act
    let taken = FolderLock::take(folder.path(), LOCK_FILE_NAME);

    // Assert
    assert!(taken.is_ok(), "{taken:?}");
}

#[test]
fn take_when_another_file_has_the_locks_name_should_fail_and_leave_it_alone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join(LOCK_FILE_NAME);
    fs::write(&path, "mine").expect("the file can be written");

    // Act
    let taken = FolderLock::take(folder.path(), LOCK_FILE_NAME);

    // Assert
    assert!(taken.is_err(), "{taken:?}");
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("mine"));
}

/// Windows refuses access to a file that is being removed for a moment, and to a folder for good.
#[test]
fn take_when_a_folder_has_the_locks_name_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join(LOCK_FILE_NAME)).expect("the folder can be created");

    // Act
    let taken = FolderLock::take(folder.path(), LOCK_FILE_NAME);

    // Assert
    assert!(taken.is_err(), "{taken:?}");
}

#[test]
fn take_when_the_folder_is_missing_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let taken = FolderLock::take(&folder.path().join("missing"), LOCK_FILE_NAME);

    // Assert
    assert!(taken.is_err(), "{taken:?}");
}

#[test]
fn take_when_many_want_the_lock_at_once_should_give_it_to_one_at_a_time() {
    // Arrange
    const TURN_COUNT: usize = 100;
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (is_held, turns) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let start = || {
        let (path, is_held, turns) = (folder.path().to_path_buf(), Arc::clone(&is_held), Arc::clone(&turns));
        thread::spawn(move || {
            for _ in 0..TURN_COUNT {
                let lock = FolderLock::take(&path, LOCK_FILE_NAME).expect("the lock is free sooner or later");
                assert!(!is_held.swap(true, Ordering::SeqCst), "somebody else holds it");
                turns.fetch_add(1, Ordering::SeqCst);
                is_held.store(false, Ordering::SeqCst);
                drop(lock);
            }
        })
    };

    // Act
    let holders = [start(), start(), start(), start()];

    // Assert
    let outcomes = holders.map(|holder| holder.join().is_ok());
    assert_eq!((outcomes, turns.load(Ordering::SeqCst)), ([true; 4], TURN_COUNT * 4));
}
