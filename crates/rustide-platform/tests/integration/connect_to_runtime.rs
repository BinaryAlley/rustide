//! Integration tests for [`connect_to_runtime`].

use std::io::ErrorKind;
#[cfg(windows)]
use std::process;

use rustide_platform::connect_to_runtime;
#[cfg(windows)]
use rustide_platform::fixtures::LocalServer;

/// A number that no process has, because all that Windows gives are multiples of 4 and no other system gives such large ones.
const MISSING_PROCESS: u32 = 4_100_000_001;

#[test]
fn connect_to_runtime_when_nobody_listens_should_return_not_found() {
    // Act
    let result = connect_to_runtime(MISSING_PROCESS);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(ErrorKind::NotFound));
}

/// Covers DIAGTOOLS-114 and MEMPROF-124: any program can take the name of the pipe of another process and pretend to be its runtime.
#[cfg(windows)]
#[test]
fn connect_to_runtime_when_the_pipe_belongs_to_another_process_should_refuse_it() {
    // Arrange
    let _server = LocalServer::start_called(&format!("dotnet-diagnostic-{MISSING_PROCESS}")).expect("the pipe can be created");

    // Act
    let result = connect_to_runtime(MISSING_PROCESS);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(ErrorKind::PermissionDenied));
}

#[cfg(windows)]
#[test]
fn connect_to_runtime_when_the_process_itself_listens_should_connect() {
    // Arrange
    let _server = LocalServer::start_called(&format!("dotnet-diagnostic-{}", process::id())).expect("the pipe can be created");

    // Act
    let result = connect_to_runtime(process::id());

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Ok(()));
}
