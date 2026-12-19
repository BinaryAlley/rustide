//! What a file on Linux or macOS keeps when it is written anew.

use std::{
    fs::{self, File, Permissions},
    io::{self, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, fchown},
    path::Path,
};

/// The permission bits of a file that only its owner can read, until it has those of the earlier file.
const ONLY_OWNER: u32 = 0o600;

/// The permission bits that let a program run with the rights of the file's owner or group.
const RUN_AS_OWNER_OR_GROUP: u32 = 0o6000;

/// Opens the file at `target`, which must be there, and so makes sure that this user may write it.
///
/// # Errors
///
/// Returns the error of the operating system when that is not so.
pub(super) fn open_for_replacing(target: &Path) -> io::Result<File> {
    File::options().write(true).open(target)
}

/// Writes `content` into the empty file at `temporary`, gives it the permission bits of `earlier` and, as far as this user may, its owner and group, and waits
/// until it is on the disk.
///
/// # Errors
///
/// Returns the error of the operating system when one of these is not possible.
pub(super) fn write_like(earlier: &File, _target: &Path, temporary: &Path, content: &[u8]) -> io::Result<()> {
    let wanted = earlier.metadata()?;
    let mut file = File::options().write(true).open(temporary)?;
    file.set_permissions(Permissions::from_mode(ONLY_OWNER))?;
    file.write_all(content)?;
    let given = file.metadata()?;
    let is_owner_kept = (given.uid(), given.gid()) == (wanted.uid(), wanted.gid()) || give_to_owner_of(&file, &wanted);
    // Writing and changing the owner take some bits away, so the bits come last. A program must not run with the rights of another owner than before.
    let mode = wanted.permissions().mode();
    file.set_permissions(Permissions::from_mode(if is_owner_kept { mode } else { mode & !RUN_AS_OWNER_OR_GROUP }))?;
    file.sync_all()
}

/// Gives `file` the owner and the group in `wanted`, or the group alone when this user may not give files away. Returns whether it has both.
fn give_to_owner_of(file: &File, wanted: &fs::Metadata) -> bool {
    let Err(error) = fchown(file, Some(wanted.uid()), Some(wanted.gid())) else { return true };
    let group = fchown(file, None, Some(wanted.gid()));
    tracing::debug!(%error, ?group, "a saved file could not be given to its earlier owner");
    false
}

/// Waits until the disk has the new entry for `target` in its folder. The file is whole either way, so a failure is only logged.
pub(super) fn sync_folder_of(target: &Path) {
    let folder = target.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    if let Err(error) = File::open(folder).and_then(|opened| opened.sync_all()) {
        tracing::warn!(%error, folder = %folder.display(), "a power failure now could bring back the earlier content of a saved file");
    }
}
