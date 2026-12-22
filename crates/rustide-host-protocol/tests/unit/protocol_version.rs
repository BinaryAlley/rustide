//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers STARTBAR-015: version 14 adds the start target to evaluated projects.
#[test]
fn protocol_version_when_read_should_be_the_version_that_describes_start_targets() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 14);
}
