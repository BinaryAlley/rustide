//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers GODEF-010: version 13 adds the symbol and each location's code to symbol location responses.
#[test]
fn protocol_version_when_read_should_be_the_version_that_describes_symbol_location_symbols_and_codes() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 13);
}
