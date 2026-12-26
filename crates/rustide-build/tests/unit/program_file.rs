//! Unit tests for looking whether the program of a start is there (DEBUGRUN-150).

use std::collections::BTreeMap;

use rustide_debug_adapter::{DebugAdapterError, LaunchRequest};

use crate::program_file::check_program_exists;

/// Returns the launch of `program` with `arguments`.
fn launch(program: &str, arguments: &[&str]) -> LaunchRequest {
    LaunchRequest {
        program: program.to_owned(),
        arguments: arguments.iter().map(|&argument| argument.to_owned()).collect(),
        working_directory: String::new(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Covers DEBUGRUN-150: the missing file is named with its whole path, whether it is the program or the library file of the .NET host.
#[test]
fn check_program_exists_when_the_file_is_missing_should_name_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let [program, library, host] = ["Zeta.exe", "Zeta.dll", "dotnet.exe"].map(|name| folder.path().join(name).to_string_lossy().into_owned());
    let cases = [
        (launch(&program, &["input.dll"]), &program),
        (launch("dotnet", &[&library]), &library),
        (launch("dotnet", &["exec", &library, "--verbose"]), &library),
        (launch(&host, &[&library]), &library),
        (launch(&host, &["--info"]), &host),
    ];

    for (request, missing) in cases {
        // Act
        let checked = check_program_exists(&request);

        // Assert
        assert_eq!(checked, Err(DebugAdapterError::ProgramMissing { path: missing.clone() }), "{request:?}");
    }
}

/// Covers DEBUGRUN-150: nothing is said against a file that is there, a program that the system looks for, and a file that is only an argument of a program.
#[test]
fn check_program_exists_when_nothing_is_known_to_be_missing_should_pass() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let missing = folder.path().join("Missing.dll").to_string_lossy().into_owned();
    let here = env!("CARGO");
    let requests = [launch(here, &[&missing]), launch("Zeta.exe", &[]), launch("dotnet", &["Zeta.dll"]), launch("dotnet", &[]), launch("", &[])];

    for request in requests {
        // Act
        let checked = check_program_exists(&request);

        // Assert
        assert_eq!(checked, Ok(()), "{request:?}");
    }
}

/// Covers DEBUGRUN-150: Windows tries an extension of its own for a program without one, so such a path is left to it.
#[cfg(windows)]
#[test]
fn check_program_exists_when_the_program_has_no_extension_should_leave_it_to_the_system() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let request = launch(&folder.path().join("tool").to_string_lossy(), &[]);

    // Act
    let checked = check_program_exists(&request);

    // Assert
    assert_eq!(checked, Ok(()));
}
