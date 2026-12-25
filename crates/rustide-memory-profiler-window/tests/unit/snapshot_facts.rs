//! Unit tests for what the tile of a snapshot says.

use rustide_workspace::MemorySnapshotError;

use crate::snapshot_facts::missing_text;

/// Covers MEMPROF-125: how much memory is missing, and that trying it all the same has failed.
#[test]
fn missing_text_when_the_last_attempt_has_failed_should_say_that_too() {
    // Arrange
    let refused = MemorySnapshotError::MemoryRefused { bytes: 3 * 1024 * 1024 };

    // Act
    let (alone, tried) = (missing_text(5 * 1024 * 1024, None), missing_text(5 * 1024 * 1024, Some(&refused)));

    // Assert
    assert!(alone.contains("5 MB"), "{alone}");
    assert!(tried.starts_with(&alone) && tried.contains("3 MB") && tried.len() > alone.len(), "{tried}");
}
