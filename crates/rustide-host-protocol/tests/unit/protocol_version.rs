//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

#[test]
fn protocol_version_when_read_should_be_the_version_that_has_what_new_files_need() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 5);
}
