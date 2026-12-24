//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers SYNTAX-092: version 16 adds the messages about unnecessary code and the settings of a request for colors.
#[test]
fn protocol_version_when_read_should_be_the_version_that_finds_unnecessary_code() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 16);
}
