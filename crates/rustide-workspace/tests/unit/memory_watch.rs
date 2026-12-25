//! Unit tests for [`MemoryWatch`].

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{
    MemorySnapshotError,
    memory_tools::MemoryTools,
    memory_watch::{MINIMUM_FREE_MEMORY, MemoryWatch},
};

/// Returns tools for which `free` bytes of memory are free, and how often that was asked.
fn tools_with(free: Option<u64>) -> (MemoryTools, Arc<AtomicUsize>) {
    let questions = Arc::new(AtomicUsize::new(0));
    let asked = Arc::clone(&questions);
    let free_memory = Box::new(move || {
        asked.fetch_add(1, Ordering::Relaxed);
        free.ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))
    });
    (MemoryTools { free_memory, ..MemoryTools::default() }, questions)
}

/// Covers MEMPROF-125: 512 MB stay free, and exactly that much is enough.
#[test]
fn check_when_too_little_would_stay_free_should_say_how_much_is_missing() {
    // Arrange
    let cases = [
        (Some(MINIMUM_FREE_MEMORY + 100), 100, Ok(())),
        (Some(MINIMUM_FREE_MEMORY + 100), 101, Err(MemorySnapshotError::NotEnoughMemory { missing: 1 })),
        (Some(0), 0, Err(MemorySnapshotError::NotEnoughMemory { missing: MINIMUM_FREE_MEMORY })),
        (Some(0), u64::MAX, Err(MemorySnapshotError::NotEnoughMemory { missing: u64::MAX })),
        (None, u64::MAX, Ok(())),
    ];

    for (free, needed, expected) in cases {
        let (tools, _) = tools_with(free);

        // Act
        let result = MemoryWatch::new(&tools).check(needed);

        // Assert
        assert_eq!(result, expected, "free: {free:?}, needed: {needed}");
    }
}

/// Covers MEMPROF-125: for what the program did not announce the memory is looked at after each 64 MB.
#[test]
fn note_when_much_was_taken_should_look_again_after_each_64_megabytes() {
    // Arrange
    let (tools, questions) = tools_with(Some(0));
    let mut watch = MemoryWatch::new(&tools);
    let interval = 64 * 1024 * 1024;

    // Act
    let before = watch.note(interval - 1);
    let count_before = questions.load(Ordering::Relaxed);
    let at_interval = watch.note(1);
    let after = watch.note(1);

    // Assert
    assert_eq!((before, count_before, after), (Ok(()), 0, Ok(())));
    assert_eq!(at_interval, Err(MemorySnapshotError::NotEnoughMemory { missing: MINIMUM_FREE_MEMORY }));
    assert_eq!(questions.load(Ordering::Relaxed), 1);
}
