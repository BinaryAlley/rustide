//! Unit tests for [`host_console_program`].

use std::{
    ffi::OsString,
    fs::{self, File},
    io::Cursor,
    process::Stdio,
};

use crate::console_host::host_console_program;

/// Returns `arguments` as the operating system gives them.
fn arguments_of(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}

/// Covers STARTBAR-023: when the program has ended, the window says with which exit code and stays open until Enter.
#[test]
fn host_console_program_when_the_program_ends_should_say_its_exit_code_and_wait_for_enter() {
    // Arrange
    let arguments = arguments_of(&["--", env!("CARGO"), "--version"]);
    let mut input = Cursor::new(b"\nleft over".to_vec());
    let mut output = Vec::new();

    // Act
    let exit_code = host_console_program(arguments, &mut input, &mut output, None);

    // Assert
    assert_eq!(exit_code, 0);
    let written = String::from_utf8_lossy(&output);
    assert!(written.contains("exit code 0"), "written: {written}");
    assert!(written.contains("Enter"), "written: {written}");
    assert_eq!(input.position(), 1, "exactly the line of the Enter key is read");
}

#[test]
fn host_console_program_when_the_program_fails_should_pass_its_exit_code_on() {
    // Arrange
    let arguments = arguments_of(&["--", env!("CARGO"), "this-is-no-cargo-command-of-any-kind"]);
    let mut output = Vec::new();

    // Act
    let exit_code = host_console_program(arguments, Cursor::new(b"\n".to_vec()), &mut output, None);

    // Assert
    assert_ne!(exit_code, 0);
    let written = String::from_utf8_lossy(&output);
    assert!(written.contains(&format!("exit code {exit_code}")), "written: {written}");
}

#[test]
fn host_console_program_when_the_program_does_not_exist_should_say_so_and_wait_for_enter() {
    // Arrange
    let arguments = arguments_of(&["--", "this-program-does-not-exist-anywhere"]);
    let mut input = Cursor::new(b"\n".to_vec());
    let mut output = Vec::new();

    // Act
    let exit_code = host_console_program(arguments, &mut input, &mut output, None);

    // Assert
    assert_eq!(exit_code, 2);
    let written = String::from_utf8_lossy(&output);
    assert!(written.contains("this-program-does-not-exist-anywhere could not be started"), "written: {written}");
    assert_eq!(input.position(), 1);
}

#[test]
fn host_console_program_when_arguments_name_no_program_should_say_what_is_missing() {
    // Arrange
    let cases = [("nothing at all", arguments_of(&[])), ("no separator", arguments_of(&["program"])), ("nothing after the separator", arguments_of(&["--"]))];

    for (case, arguments) in cases {
        let mut output = Vec::new();

        // Act
        let exit_code = host_console_program(arguments, Cursor::new(Vec::new()), &mut output, None);

        // Assert
        assert_eq!(exit_code, 2, "case: {case}");
        assert!(String::from_utf8_lossy(&output).contains("needs --"), "case: {case}");
    }
}

/// Covers STARTBAR-023: the program gets the streams that the console host was given for it, not those of the console host.
#[test]
fn host_console_program_when_given_streams_for_the_program_should_run_it_with_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let written_path = folder.path().join("written.txt");
    let written = File::create(&written_path).expect("the file can be created");
    let arguments = arguments_of(&["--", env!("CARGO"), "--version"]);
    let mut output = Vec::new();
    let streams = [Stdio::null(), Stdio::from(written), Stdio::null()];

    // Act
    let exit_code = host_console_program(arguments, Cursor::new(b"\n".to_vec()), &mut output, Some(streams));

    // Assert
    assert_eq!(exit_code, 0);
    let text = fs::read_to_string(&written_path).expect("the file can be read");
    assert!(text.starts_with("cargo "), "written by the program: {text}");
}
