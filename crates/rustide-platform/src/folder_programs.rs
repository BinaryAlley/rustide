//! Starting the program that the operating system uses to show a folder or to open a terminal in it (GITREMOTE-022).

use std::{io, path::Path, process::Command};

/// Starts the file manager of the operating system to show `folder`, without waiting for it to end.
///
/// # Errors
///
/// Returns why the program could not be started.
pub fn open_in_file_manager(folder: &Path) -> io::Result<()> {
    file_manager_command(folder).spawn().map(drop)
}

/// Opens `url` in the browser that the operating system uses for it, without waiting for the browser to end (GITREMOTE-021).
///
/// # Errors
///
/// Returns why the browser could not be started.
pub fn open_url(url: &str) -> io::Result<()> {
    browser_command(url).spawn().map(drop)
}

/// Returns the command that opens `url` in the browser of the operating system (GITREMOTE-021).
#[cfg(windows)]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("cmd.exe");
    command.args(["/C", "start", "", url]);
    command
}

/// Returns the command that opens `url` in the browser of the operating system (GITREMOTE-021).
#[cfg(target_os = "macos")]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("open");
    command.arg(url);
    command
}

/// Returns the command that opens `url` in the browser of the operating system (GITREMOTE-021).
#[cfg(all(unix, not(target_os = "macos")))]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    command
}

/// Starts a terminal of the operating system in `folder`, without waiting for it to end.
///
/// # Errors
///
/// Returns why no terminal program could be started.
pub fn open_in_terminal(folder: &Path) -> io::Result<()> {
    let mut last_error = None;
    for candidate in terminal_candidates() {
        match terminal_command(candidate, folder).spawn() {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => last_error = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no terminal program was found")))
}

/// Returns the command that starts the file manager of the operating system to show `folder`.
#[cfg(windows)]
fn file_manager_command(folder: &Path) -> Command {
    let mut command = Command::new("explorer.exe");
    command.arg(folder);
    command
}

/// Returns the command that starts the file manager of the operating system to show `folder`.
#[cfg(target_os = "macos")]
fn file_manager_command(folder: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg(folder);
    command
}

/// Returns the command that starts the file manager of the operating system to show `folder`.
#[cfg(all(unix, not(target_os = "macos")))]
fn file_manager_command(folder: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(folder);
    command
}

/// Returns the terminal programs to try, the one the desktop most likely installed first.
#[cfg(windows)]
fn terminal_candidates() -> &'static [&'static str] {
    &["cmd.exe"]
}

/// Returns the terminal programs to try, the one the desktop most likely installed first.
#[cfg(target_os = "macos")]
fn terminal_candidates() -> &'static [&'static str] {
    &["Terminal"]
}

/// Returns the terminal programs to try, the one the desktop most likely installed first.
#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_candidates() -> &'static [&'static str] {
    &["x-terminal-emulator", "gnome-terminal", "konsole", "xfce4-terminal"]
}

/// Returns the command that starts `program` as a terminal in `folder`.
#[cfg(windows)]
fn terminal_command(program: &str, folder: &Path) -> Command {
    let mut command = Command::new(program);
    command.arg("/K").current_dir(folder);
    command
}

/// Returns the command that starts `program` as a terminal in `folder`.
#[cfg(target_os = "macos")]
fn terminal_command(program: &str, folder: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-a").arg(program).arg(folder);
    command
}

/// Returns the command that starts `program` as a terminal in `folder`.
#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_command(program: &str, folder: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(folder);
    command
}

#[cfg(test)]
#[path = "../tests/unit/folder_programs.rs"]
mod tests;
