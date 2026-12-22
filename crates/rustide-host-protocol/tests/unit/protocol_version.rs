//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers TESTEXP-120: version 15 adds the messages that find and run tests.
#[test]
fn protocol_version_when_read_should_be_the_version_that_finds_and_runs_tests() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 15);
}
