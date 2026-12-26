//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers BUILDCONFIG-025: version 24 has the path of the solution in the request to evaluate projects. Version 23 let a completion request have an input.
#[test]
fn protocol_version_when_read_should_be_the_version_that_names_the_solution_of_projects() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 24);
}
