//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers DIAG-044: version 20 adds the message about files that were changed on the disk.
#[test]
fn protocol_version_when_read_should_be_the_version_that_tells_of_changed_files() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 20);
}
