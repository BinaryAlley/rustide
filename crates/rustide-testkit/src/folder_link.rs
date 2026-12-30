//! [`link_folder`]: links between folders, for the tests of what a path leads to.

use std::{io, path::Path};

/// Makes `link` lead to `folder`, which need not exist. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made, such as that something lies at `link` already.
#[cfg(windows)]
pub fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::process::Command;

    // The command takes what follows a slash for an option.
    let places = [link, folder].map(|path| path.to_string_lossy().replace('/', "\\"));
    let output = Command::new("cmd").args(["/c", "mklink", "/J"]).args(places).output()?;
    if output.status.success() { Ok(()) } else { Err(io::Error::other(String::from_utf8_lossy(&output.stderr).into_owned())) }
}

/// Makes `link` lead to `folder`, which need not exist.
///
/// # Errors
///
/// Returns why it could not be made, such as that something lies at `link` already.
#[cfg(unix)]
pub fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

#[cfg(test)]
#[path = "../tests/unit/folder_link.rs"]
mod tests;
