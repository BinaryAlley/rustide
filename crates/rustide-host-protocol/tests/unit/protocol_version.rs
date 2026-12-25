//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers FORMAT-019 and FORMAT-020: version 18 adds the messages that format code.
#[test]
fn protocol_version_when_read_should_be_the_version_that_formats_code() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 18);
}
