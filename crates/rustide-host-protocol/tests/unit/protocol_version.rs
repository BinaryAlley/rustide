//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers IMMEDIATE-030: version 23 lets a completion request have an input. The versions 21 and 22 belong to other messages.
#[test]
fn protocol_version_when_read_should_be_the_version_that_completes_an_input() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 23);
}
