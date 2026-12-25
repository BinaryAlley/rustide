//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers FINDREF-024 to FINDREF-027: version 19 adds the messages that find references.
#[test]
fn protocol_version_when_read_should_be_the_version_that_finds_references() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 19);
}
