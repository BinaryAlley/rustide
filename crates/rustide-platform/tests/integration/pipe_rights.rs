//! Integration tests for [`rustide_platform::fixtures::pipe_rights`], on which the tests of who may connect to a pipe rely.

use std::process;

use rustide_platform::fixtures::{LocalServer, pipe_rights};

/// The operating system lets everybody read a pipe that was created without rights of its own (public documentation of named pipe security).
#[test]
fn pipe_rights_when_a_pipe_has_no_rights_of_its_own_should_say_that_everybody_can_read_it() {
    // Arrange
    let server = LocalServer::start_called(&format!("rustide-test-rights-{}", process::id())).expect("a server starts");

    // Act
    let rights = pipe_rights(server.path()).expect("the user can read the rights");

    // Assert
    assert!(rights.contains("(A;") && rights.contains(";;;WD)"), "the rights are {rights}");
}
