//! Unit tests for starting the program of a project (STARTBAR-023).

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

use crate::program_start::{ProgramStart, start_command, start_program};

/// Returns the start of `cargo --version` in the folder of this crate, as a console program or not.
fn cargo_version(is_console_program: bool) -> ProgramStart {
    ProgramStart {
        command: env!("CARGO").to_owned(),
        arguments: vec!["--version".to_owned()],
        working_directory: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        environment: BTreeMap::new(),
        is_console_program,
    }
}

/// Returns the program and the arguments of `command`.
fn parts_of(command: &Command) -> Vec<&OsStr> {
    [command.get_program()].into_iter().chain(command.get_args()).collect()
}

/// Covers STARTBAR-023: a program with windows of its own is started as it is, in its working directory, on every system and without the console host.
#[test]
fn start_command_when_the_program_has_windows_of_its_own_should_start_it_by_itself() {
    // Arrange
    let start = cargo_version(false);

    for (console_host, can_show_console) in [(None, false), (Some(Path::new("rustide-cli")), true)] {
        // Act
        let command = start_command(&start, console_host, can_show_console);

        // Assert
        let command = command.expect("a program with windows of its own starts everywhere");
        assert_eq!(parts_of(&command), [OsStr::new(env!("CARGO")), OsStr::new("--version")]);
        assert_eq!(command.get_current_dir(), Some(Path::new(env!("CARGO_MANIFEST_DIR"))));
    }
}

/// Covers STARTBAR-023: a console program runs under the console host, which gets the program and its arguments after `console --window --`.
#[test]
fn start_command_when_the_program_is_a_console_program_should_run_it_under_the_console_host() {
    // Arrange
    let start = cargo_version(true);

    // Act
    let command = start_command(&start, Some(Path::new("rustide-cli")), true);

    // Assert
    let command = command.expect("the console program can be started");
    let expected = ["rustide-cli", "console", "--window", "--", env!("CARGO"), "--version"].map(OsStr::new);
    assert_eq!(parts_of(&command), expected);
    assert_eq!(command.get_current_dir(), Some(Path::new(env!("CARGO_MANIFEST_DIR"))));
}

/// Covers DEBUGRUN-182: the variables of a start are given to what is started, which is the console host for a console program.
#[test]
fn start_command_when_the_start_has_variables_should_set_them() {
    for is_console_program in [false, true] {
        // Arrange
        let environment = BTreeMap::from([("WATER".to_owned(), "high".to_owned())]);
        let start = ProgramStart { environment, ..cargo_version(is_console_program) };

        // Act
        let command = start_command(&start, Some(Path::new("rustide-cli")), true);

        // Assert
        let command = command.expect("the program can be started");
        let variables: Vec<_> = command.get_envs().collect();
        assert_eq!(variables, [(OsStr::new("WATER"), Some(OsStr::new("high")))], "console program: {is_console_program}");
    }
}

/// Covers STARTBAR-023: without the console host a console program is not started, and the reason names what is missing.
#[test]
fn start_command_when_there_is_no_console_host_should_refuse_a_console_program() {
    // Arrange
    let start = cargo_version(true);

    // Act
    let command = start_command(&start, None, true);

    // Assert
    assert!(command.is_err_and(|reason| reason.contains("console host")));
}

/// Covers STARTBAR-023, "Windows only so far": where no console window can be opened, a console program is not started.
#[test]
fn start_command_when_no_console_window_can_be_opened_should_refuse_a_console_program() {
    // Arrange
    let start = cargo_version(true);

    // Act
    let command = start_command(&start, Some(Path::new("rustide-cli")), false);

    // Assert
    assert!(command.is_err_and(|reason| reason.contains("Console programs")));
}

/// Covers STARTBAR-023: a console host that is not where it should be counts as none.
#[test]
fn start_program_when_the_console_host_does_not_exist_should_refuse_a_console_program() {
    // Arrange
    let start = cargo_version(true);

    // Act
    let program = start_program(&start, Some(Path::new("this-console-host-does-not-exist-anywhere")));

    // Assert
    assert!(program.is_err_and(|reason| reason.contains("console")));
}

/// Covers STARTBAR-023 and STARTBAR-043: the started program has a process, and its exit code is known when it has ended.
#[test]
fn start_program_when_the_program_exists_should_start_it_and_tell_its_exit_code() {
    // Arrange
    let start = cargo_version(false);

    // Act
    let program = start_program(&start, None);

    // Assert
    let program = program.expect("cargo can be started");
    assert_ne!(program.process_id, 0);
    assert!(format!("{program:?}").contains("process_id"), "the program shows which process it is");
    assert_eq!((program.wait)(), Some(0));
}

/// Covers the edge case "The program cannot be started": the reason is the operating system's.
#[test]
fn start_program_when_the_program_does_not_exist_should_return_the_reason() {
    // Arrange
    let start = ProgramStart { command: "this-program-does-not-exist-anywhere".to_owned(), ..cargo_version(false) };

    // Act
    let program = start_program(&start, None);

    // Assert
    assert!(program.is_err_and(|reason| !reason.is_empty()));
}
