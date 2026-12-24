//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers DIAG-040 and DIAG-041: version 17 adds the messages about the errors, warnings and messages of a document.
#[test]
fn protocol_version_when_read_should_be_the_version_that_finds_diagnostics() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 17);
}
