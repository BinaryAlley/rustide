//! Integration tests for [`rustide_platform::show_console_window`], [`rustide_platform::can_show_console_window`] and [`rustide_platform::open_console`].

use std::{io::Write as _, process::Command};

use rustide_platform::{can_show_console_window, open_console, show_console_window};

#[test]
fn open_console_when_called_should_return_a_console_that_takes_what_is_written_or_the_reason_of_the_system() {
    // Act
    let console = open_console();

    // Assert
    match console {
        Ok((_input, mut output)) => assert_eq!(output.write(b"").ok(), Some(0)),
        Err(error) => assert_ne!(error.raw_os_error(), None, "a test that runs without a console is told so by the system: {error}"),
    }
}

#[test]
fn can_show_console_window_when_called_should_say_yes_only_where_the_system_opens_one() {
    // Act
    let can_show = can_show_console_window();

    // Assert
    assert_eq!(can_show, cfg!(windows));
}

#[test]
fn show_console_window_when_applied_should_leave_the_program_and_its_arguments_as_they_are() {
    // Arrange
    let mut command = Command::new(env!("CARGO"));
    command.arg("--version");

    // Act
    show_console_window(&mut command);

    // Assert
    assert_eq!(command.get_program(), env!("CARGO"));
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["--version"]);
}
