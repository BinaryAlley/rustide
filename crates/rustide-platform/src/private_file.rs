//! Files that only the user can read.

use std::{
    fs::File,
    io::{self, Write as _},
    path::Path,
};
#[cfg(unix)]
use std::{fs::Permissions, os::unix::fs::PermissionsExt as _};

use crate::temporary_file::TemporaryFile;

/// Gives the file at `path` the content `content`, or creates it, so that everybody sees the earlier file or the new one as a whole, and waits until the new
/// one is on the disk. Only this user can read it on Linux and macOS. On Windows it gets the rights of its folder, so that has to be one of the user's own.
/// A link at `path` is replaced and not followed.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be written. Then everything is as it was.
pub fn write_private_file(path: &Path, content: &[u8]) -> io::Result<()> {
    // The name of a temporary file tells something about its text, which is nobody's business here, so it is given none.
    let temporary = TemporaryFile::create_beside(path, None, &[])?;
    let mut file = File::options().write(true).open(temporary.path())?;
    #[cfg(unix)]
    file.set_permissions(Permissions::from_mode(0o600))?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    temporary.put_in_place(path)
}
