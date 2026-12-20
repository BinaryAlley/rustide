//! Unit tests for the commands that open a folder or a terminal in it.

use std::path::Path;

use crate::folder_programs::{file_manager_command, terminal_candidates, terminal_command};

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
