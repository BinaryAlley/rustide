//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

#[test]
fn protocol_version_when_read_should_be_the_version_that_tells_when_the_language_services_know_more() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 6);
}
