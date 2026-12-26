//! Unit tests for [`DebugAdapterLaunchOptions`].

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::{DebugAdapterError, DebugAdapterLaunchOptions, debug_adapter_launch_options::adapter_path_from};

#[test]
fn command_when_called_should_run_the_debugger_as_a_debug_adapter() {
    // Arrange
    let options = DebugAdapterLaunchOptions::new(PathBuf::from("tools/netcoredbg/netcoredbg"));

    // Act
    let command = options.command();

    // Assert
    assert_eq!(command.get_program(), "tools/netcoredbg/netcoredbg");
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["--interpreter=vscode"]);
}

#[test]
fn adapter_path_from_when_the_variable_is_set_should_return_its_value() {
    // Act
    let path = adapter_path_from(Some(OsString::from("custom/netcoredbg")), Some(PathBuf::from("bin/rustide")));

    // Assert
    assert_eq!(path, Path::new("custom/netcoredbg"));
}

#[test]
fn adapter_path_from_when_the_variable_is_not_set_should_look_beside_the_running_program() {
    // Act
    let path = adapter_path_from(None, Some(Path::new("bin").join("rustide")));

    // Assert
    assert!(path.starts_with(Path::new("bin").join("netcoredbg")), "unexpected path: {}", path.display());
    assert_eq!(path.file_stem(), Some("netcoredbg".as_ref()));
}

#[test]
fn from_environment_when_called_should_name_the_debugger_this_process_would_run() {
    // Act
    let options = DebugAdapterLaunchOptions::from_environment();

    // Assert
    assert_eq!(options.adapter_path(), adapter_path_from(env::var_os("RUSTIDE_DEBUG_ADAPTER_PATH"), env::current_exe().ok()));
}

#[test]
fn spawn_when_the_program_does_not_exist_should_return_start_failed() {
    // Arrange
    let options = DebugAdapterLaunchOptions::new(Path::new("no-such-folder-for-a-debugger").join("netcoredbg"));

    // Act
    let result = options.spawn();

    // Assert
    let error = result.expect_err("a program that does not exist cannot be started");
    assert!(matches!(&error, DebugAdapterError::StartFailed { reason } if reason.contains("no-such-folder-for-a-debugger")), "unexpected error: {error}");
}

/// Covers NEWPROJ-115: when the system does not say where Rustide's program is, the debugger is not looked for in the current folder.
#[test]
fn spawn_when_nobody_knows_where_the_debugger_is_should_say_why() {
    // Arrange
    let options = DebugAdapterLaunchOptions::new(adapter_path_from(None, None));

    // Act
    let result = options.spawn();

    // Assert
    let error = result.expect_err("nobody knows where the debugger is");
    let says_why = |reason: &str| reason.contains("does not say where Rustide's program is");
    assert!(matches!(&error, DebugAdapterError::StartFailed { reason } if says_why(reason)), "unexpected error: {error}");
}

#[test]
fn spawn_when_the_program_exists_should_return_a_connection_with_its_process() {
    // Arrange
    let options = DebugAdapterLaunchOptions::new(PathBuf::from("whoami"));

    // Act
    let connection = options.spawn();

    // Assert
    let connection = connection.expect("every system this runs on has a whoami program");
    assert!(connection.process.is_some());
}
