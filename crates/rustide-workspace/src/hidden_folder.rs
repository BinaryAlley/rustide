//! The hidden folder beside a solution file in which Rustide keeps what belongs to the solution (ADR 0007).

use std::{
    fs::{self, DirBuilder},
    io,
    path::{Path, PathBuf},
};

use rustide_platform::{hide_folder, write_whole_file};

/// The name of the folder.
const HIDDEN_FOLDER_NAME: &str = ".rt";

/// The name of the file that keeps the folder out of Git, itself included.
const IGNORE_FILE_NAME: &str = ".gitignore";

/// What that file holds.
const IGNORE_EVERYTHING: &[u8] = b"*\n";

/// What is at a path, without following a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    /// A real folder.
    Folder,
    /// An ordinary file.
    File,
    /// A link, wherever it leads, or something that is no file on the disk, such as a pipe.
    Other,
}

/// Returns where the folder is for the solutions whose files are in `solution_folder`.
pub(crate) fn hidden_folder_in(solution_folder: &Path) -> PathBuf {
    solution_folder.join(HIDDEN_FOLDER_NAME)
}

/// Makes the folder for the solutions in `solution_folder`, and the folder `below` in it, as far as they are missing (SOLSTATE-002, SOLSTATE-003). A
/// solution's folder that is gone is not made again (SOLSTATE-008), and nothing is made behind a link (SOLSTATE-009).
///
/// # Errors
///
/// Returns the error of the operating system when something cannot be made, and one of its own when a link or a file is in the place of a folder.
pub(crate) fn prepare_hidden_folder(solution_folder: &Path, below: &Path) -> io::Result<()> {
    let mut folder = hidden_folder_in(solution_folder);
    if create_if_missing(&folder)? {
        hide_folder(&folder)?;
    }
    let ignore_file = folder.join(IGNORE_FILE_NAME);
    let is_missing = || entry_kind(&ignore_file).is_ok_and(|kind| kind.is_none());
    if is_missing()
        && let Err(error) = write_whole_file(&ignore_file, IGNORE_EVERYTHING)
        // Another Rustide can have made it at the same moment.
        && is_missing()
    {
        return Err(error);
    }
    for part in below.components() {
        folder.push(part);
        create_if_missing(&folder)?;
    }
    Ok(())
}

/// Returns what is at `path`, or `None` when nothing is. A link counts as a link, wherever it leads.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot tell.
pub(crate) fn entry_kind(path: &Path) -> io::Result<Option<EntryKind>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(Some(EntryKind::Folder)),
        Ok(metadata) if metadata.is_file() => Ok(Some(EntryKind::File)),
        Ok(_) => Ok(Some(EntryKind::Other)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Returns the error for what is at `path` and is not the ordinary file or folder that Rustide wants to use.
pub(crate) fn in_the_way(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, format!("a link or something else is in the way at {}", path.display()))
}

/// Makes the folder at `path`, in a folder that is there, and returns whether it was missing.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be made, and one of its own when a link or a file is there.
fn create_if_missing(path: &Path) -> io::Result<bool> {
    let is_made = match entry_kind(path)? {
        Some(_) => false,
        None => match DirBuilder::new().create(path) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
            Err(error) => return Err(error),
        },
    };
    if is_made || entry_kind(path)? == Some(EntryKind::Folder) { Ok(is_made) } else { Err(in_the_way(path)) }
}

#[cfg(test)]
#[path = "../tests/unit/hidden_folder.rs"]
mod tests;
