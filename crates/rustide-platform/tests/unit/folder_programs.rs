//! Unit tests for the commands that open a folder or a terminal in it.

use std::{ffi::OsStr, io, path::Path};

use crate::folder_programs::{browser_command, file_manager_command, open_url, terminal_candidates, terminal_command};

#[test]
fn browser_command_when_called_should_pass_the_url_to_the_systems_browser() {
    // Arrange
    let url = "https://example.com/team/project?a=1&b=2";

    // Act
    let command = browser_command(url);

    // Assert
    let program = Path::new(command.get_program()).file_stem().and_then(OsStr::to_str).unwrap_or_default().to_lowercase();
    assert!(!["cmd", "powershell", "pwsh", "sh", "bash"].contains(&program.as_str()), "a shell would read \"&\" as the start of another command: {program}");
    assert_eq!(command.get_args().last(), Some(OsStr::new(url)), "the address goes on whole");
}

/// Covers GITREMOTE-021: an address can come from a stranger, such as that of the server of a cloned repository, so nothing is started for one that is not
/// whole.
#[test]
fn open_url_when_the_address_is_none_of_a_web_page_should_start_nothing() {
    for address in
        ["", "calc.exe", "file:///C:/Windows/System32/calc.exe", "ms-settings:display", "https://", "https://example.com/a b", "http://example.com/\"&calc"]
    {
        // Act
        let refused = open_url(address).expect_err("nothing is started");

        // Assert
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput, "{address}");
    }
}

#[test]
fn file_manager_command_when_called_should_pass_the_folder_to_the_systems_program() {
    // Arrange
    let folder = Path::new("some/folder");

    // Act
    let command = file_manager_command(folder);
    #[cfg(windows)]
    let (program, arguments) = ("explorer.exe", vec![folder.as_os_str().to_owned()]);
    #[cfg(target_os = "macos")]
    let (program, arguments) = ("open", vec![folder.as_os_str().to_owned()]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let (program, arguments) = ("xdg-open", vec![folder.as_os_str().to_owned()]);

    // Assert
    assert_eq!(command.get_program(), program);
    assert_eq!(command.get_args().collect::<Vec<_>>(), arguments);
}

#[test]
fn terminal_command_when_called_should_start_in_the_folder() {
    // Arrange
    let folder = Path::new("some/folder");

    // Act
    let candidates = terminal_candidates();
    let command = terminal_command(candidates.first().copied().unwrap_or("terminal"), folder);

    // Assert
    assert_ne!(candidates.len(), 0, "every system has a terminal");
    #[cfg(windows)]
    assert!(command.get_args().any(|argument| argument == "/K"));
    #[cfg(target_os = "macos")]
    assert!(command.get_args().any(|argument| argument == folder.as_os_str()));
    #[cfg(all(unix, not(target_os = "macos")))]
    assert_eq!(command.get_current_dir(), Some(folder));
}
