//! Behavior tests of the real `rustide-cli console`, under which Rustide runs the console programs that it starts (STARTBAR-023).

use std::{
    io::{self, Write as _},
    process::{Output, Stdio},
};

use crate::rustide_cli_program::rustide_cli;

/// Runs `rustide-cli console` with `arguments`, presses Enter, and waits until it has ended.
///
/// # Errors
///
/// Returns why it could not be run.
fn run_console_host(arguments: &[&str]) -> io::Result<Output> {
    let mut command = rustide_cli();
    command.arg("console").args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut host = command.spawn()?;
    if let Some(mut input) = host.stdin.take() {
        input.write_all(b"\n")?;
    }
    host.wait_with_output()
}

/// Covers STARTBAR-023: the program runs in the console of the console host, which says then how it ended and ends on Enter with the program's exit code.
#[test]
fn main_when_run_as_console_host_should_run_the_program_and_say_how_it_ended() {
    // Act
    let ended = run_console_host(&["--", env!("CARGO"), "--version"]).expect("the console host runs");

    // Assert
    let written = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success(), "status: {}", ended.status);
    assert!(written.starts_with("cargo "), "the program writes first: {written}");
    assert!(written.contains("exit code 0"), "written: {written}");
}

/// Covers STARTBAR-023: the exit code of a program that failed is that of the console host.
#[test]
fn main_when_the_program_of_the_console_host_fails_should_end_with_its_exit_code() {
    // Act
    let ended = run_console_host(&["--", env!("CARGO"), "this-is-no-cargo-command-of-any-kind"]).expect("the console host runs");

    // Assert
    let code = ended.status.code().expect("the console host ends by itself");
    assert_ne!(code, 0);
    assert!(String::from_utf8_lossy(&ended.stdout).contains(&format!("exit code {code}")));
}

/// Covers STARTBAR-023: a console host that is told no program says what is missing and fails.
#[test]
fn main_when_the_console_host_is_told_no_program_should_fail_and_say_what_is_missing() {
    // Act
    let ended = run_console_host(&[]).expect("the console host runs");

    // Assert
    assert_eq!(ended.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&ended.stdout).contains("needs --"));
}
