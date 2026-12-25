//! Unit tests for [`DriveSpace`].

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;

use crate::{HeapSnapshotError, drive_space::DriveSpace, heap_snapshot_limits::HeapSnapshotLimits};

/// Returns the watch for the file `path`, with 100 bytes that have to be free and a look after each 10, and the folders that it has asked about.
fn watch(path: &str, mut free_space: impl FnMut() -> io::Result<u64> + Send + 'static) -> (DriveSpace, Arc<Mutex<Vec<PathBuf>>>) {
    let limits = HeapSnapshotLimits { minimum_free_space: 100, free_space_interval: 10, ..HeapSnapshotLimits::default() };
    let folders = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::clone(&folders);
    let ask = move |folder: &Path| {
        asked.lock().push(folder.to_owned());
        free_space()
    };
    (DriveSpace::new(Path::new(path), &limits, Box::new(ask)), folders)
}

/// Covers MEMPROF-107.
#[test]
fn check_when_called_should_need_the_minimum() {
    for (free, is_enough) in [(0, false), (99, false), (100, true), (u64::MAX, true)] {
        // Arrange
        let (mut space, _folders) = watch("snapshot.heap", move || Ok(free));

        // Act
        let result = space.check();

        // Assert
        assert_eq!(result.is_ok(), is_enough, "{free} bytes are free: {result:?}");
    }
}

/// Covers MEMPROF-107: a drive that cannot be asked is not taken for an empty one.
#[test]
fn check_when_the_system_does_not_tell_should_fail() {
    // Arrange
    let (mut space, _folders) = watch("snapshot.heap", || Err(io::ErrorKind::PermissionDenied.into()));

    // Act
    let result = space.check();

    // Assert
    assert!(matches!(result, Err(HeapSnapshotError::FileFailed { .. })), "{result:?}");
}

#[test]
fn check_when_the_file_has_no_folder_should_ask_about_the_current_one() {
    for (path, expected) in [("snapshot.heap", "."), ("folder/snapshot.heap", "folder")] {
        // Arrange
        let (mut space, folders) = watch(path, || Ok(100));

        // Act
        space.check().expect("enough is free");

        // Assert
        assert_eq!(*folders.lock(), [Path::new(expected)], "path: {path}");
    }
}

/// Covers MEMPROF-107: the drive is asked again each time that enough was written, also when that came in one piece.
#[test]
fn take_written_when_enough_was_written_should_look_again() {
    // Arrange
    let (mut space, folders) = watch("snapshot.heap", || Ok(100));

    // Act
    let counts = [9, 1, 9, 50, 1, u64::MAX].map(|count| {
        space.take_written(count).expect("enough is free");
        folders.lock().len()
    });

    // Assert
    assert_eq!(counts, [0, 1, 1, 2, 2, 3]);
}
