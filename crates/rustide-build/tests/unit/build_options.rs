//! Unit tests for how [`BuildOptions`] start the debugger of a debugging session.

use std::path::PathBuf;

use rustide_debug_adapter::{DebugAdapterError, DebugAdapterLaunchOptions, fixtures::FakeDebugAdapter};
use rustide_workspace::WorkspaceError;

use crate::BuildOptions;

/// Returns options whose builds cannot start, since no test here builds.
fn options() -> BuildOptions {
    BuildOptions::with_connection(|| Err(WorkspaceError::HostStartFailed { reason: "no test here builds".to_owned() }))
}

#[test]
fn with_debugger_connection_when_a_session_starts_its_debugger_should_get_the_connection_from_the_function() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let options = options().with_debugger_connection(fake_adapter.connector());
    let before = fake_adapter.start_count();

    // Act
    let is_started = (options.debugger_connector())().is_ok();

    // Assert
    assert_eq!((before, is_started, fake_adapter.start_count()), (0, true, 1));
}

#[test]
fn with_debugger_when_the_debugger_does_not_exist_should_say_that_it_could_not_be_started() {
    // Arrange
    let debugger_options = DebugAdapterLaunchOptions::new(PathBuf::from("this-debugger-does-not-exist-anywhere"));
    let options = options().with_debugger(debugger_options);

    // Act
    let connection = (options.debugger_connector())();

    // Assert
    assert!(matches!(connection, Err(DebugAdapterError::StartFailed { .. })), "a debugger that is not there cannot be started");
}
