//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers BUILDCONFIG-020: version 12 adds the optional configuration and platform to workspace and evaluation requests.
#[test]
fn protocol_version_when_read_should_be_the_version_that_describes_inheritance_symbol_locations_and_configuration_pairs() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 12);
}
