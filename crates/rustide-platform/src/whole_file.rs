//! Writing a file as a whole or not at all.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use crate::whole_file::unix::{open_for_replacing, sync_folder_of, write_like};
#[cfg(windows)]
use crate::whole_file::windows::{open_for_replacing, write_like};
use crate::{PathDestination, temporary_file::TemporaryFile};

#[cfg(windows)]
mod access_rights;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

/// Gives the file at `path` the content `content`, or creates it. This blocks, so it belongs on a background thread.
///
/// - The content goes to a new file in the same folder, which takes the place of the earlier one in one step once it is on the disk. So there is always either
///   the earlier file or the new one, as a whole, also after a power failure. Only a power failure or the end of this process can leave the new file behind
///   under its temporary name, which no [`FolderWatch`](crate::FolderWatch) reports.
/// - When `path` is a link, the file that it leads to is written, over however many links. When there is nothing yet where it leads, the file is created there.
/// - The file keeps its permission bits on Linux and macOS, and its access rights, attributes, streams and time of creation on Windows. On Linux and macOS it
///   also keeps its owner and group as far as this user may give files to them; otherwise the new file belongs to this user. Further access lists and extended
///   attributes are not kept there.
/// - When the file has several names (hard links), only the one at `path` gets the new content. The others keep the earlier one.
///
/// # Errors
///
/// Returns why the file could not be written: it is protected against writing, it is something else than a file, its links lead to each other, or what the
/// operating system reported. Then everything is as it was.
pub fn write_whole_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let target = file_behind_links(path)?;
    let temporary = match fs::metadata(&target) {
        Ok(metadata) => {
            check_is_writable_file(&metadata)?;
            let earlier = open_for_replacing(&target)?;
            let temporary = TemporaryFile::create_beside(&target)?;
            write_like(&earlier, &target, temporary.path(), content)?;
            temporary
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let temporary = TemporaryFile::create_beside(&target)?;
            let mut file = File::options().write(true).open(temporary.path())?;
            file.write_all(content)?;
            file.sync_all()?;
            temporary
        }
        Err(error) => return Err(error),
    };
    temporary.put_in_place(&target)?;
    #[cfg(unix)]
    sync_folder_of(&target);
    Ok(())
}

/// Returns `path`, or where it leads when it is a link. Links on the way to its folder need no attention, because the new file takes the same way.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can say where the link leads.
fn file_behind_links(path: &Path) -> io::Result<PathBuf> {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink()) {
        return Ok(path.to_path_buf());
    }
    fs::canonicalize(path).or_else(|error| {
        let missing = (error.kind() == io::ErrorKind::NotFound).then(|| PathDestination::of(path));
        missing.as_ref().and_then(PathDestination::path).map(Path::to_path_buf).ok_or(error)
    })
}

/// Checks that something with `metadata` is a file that may be written. The operating system may still refuse it later.
///
/// # Errors
///
/// Returns an error that says which of the two it is not.
fn check_is_writable_file(metadata: &fs::Metadata) -> io::Result<()> {
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "this is not a file"));
    }
    if metadata.permissions().readonly() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is protected against writing"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/whole_file.rs"]
mod tests;
