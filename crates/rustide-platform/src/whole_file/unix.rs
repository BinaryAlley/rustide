//! What a file on Linux or macOS keeps when it is written anew, and how others see that a save is running.

use std::{
    fs::{self, File, Permissions, TryLockError},
    io::{self, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, chown, fchown},
    path::Path,
};

/// The permission bits of a file that only its owner can read, until it has those of the earlier file.
const ONLY_OWNER: u32 = 0o600;

/// The permission bit of a folder that gives its group to every new file in it.
const GIVES_GROUP: u32 = 0o2000;

/// The permission bits that let a program run with the rights of the file's owner or group.
const RUN_AS_OWNER_OR_GROUP: u32 = 0o6000;

/// How many bytes of an access list are read. A longer one, with hundreds of users, counts as unknown.
#[cfg(target_os = "linux")]
const LONGEST_ACCESS_LIST: usize = 4096;

/// Opens the file at `target`, which must be there, and so makes sure that this user may write it.
///
/// # Errors
///
/// Returns the error of the operating system when that is not so.
pub(crate) fn open_for_replacing(target: &Path) -> io::Result<File> {
    File::options().write(true).open(target)
}

/// Opens the file at `target` for reading. Linux and macOS have no way to keep others from writing it meanwhile.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened.
pub(crate) fn open_without_writers(target: &Path) -> io::Result<File> {
    File::open(target)
}

/// Writes `content` into the empty file at `temporary`, gives it the permission bits of `earlier` and, as far as this user may, its owner and group, and waits
/// until it is on the disk.
///
/// # Errors
///
/// Returns the error of the operating system when one of these is not possible.
pub(crate) fn write_like(earlier: &File, _target: &Path, temporary: &Path, content: &[u8]) -> io::Result<()> {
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

/// Creates an empty file at `path`, where there is none yet. As long as the result lives, [`open_if_unused`] tells everybody that the file is in use.
///
/// # Errors
///
/// Returns an error of the kind [`io::ErrorKind::AlreadyExists`] when the name is taken or somebody took the new file away at once, and the error of the
/// operating system when the file cannot be created.
pub(crate) fn create_held(path: &Path) -> io::Result<File> {
    let file = File::options().read(true).write(true).create_new(true).open(path)?;
    if let Err(error) = file.lock() {
        // Without locks on this disk nobody can open the file as unused either, so it is left alone.
        tracing::debug!(%error, "a temporary file could not be locked");
    }
    if is_at(&file, path)? { Ok(file) } else { Err(io::ErrorKind::AlreadyExists.into()) }
}

/// Opens the file at `path`, or returns `None` when a save has it open. Until the result is dropped nobody else can open it like this.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened for another reason or nobody can tell, such as on a disk without locks.
pub(crate) fn open_if_unused(path: &Path) -> io::Result<Option<File>> {
    // Some network drives lock only what is open for writing.
    let file = File::options().read(true).write(true).open(path)?;
    match file.try_lock() {
        // The save may have ended just before the lock.
        Ok(()) if is_at(&file, path)? => Ok(Some(file)),
        Ok(()) => Err(io::ErrorKind::NotFound.into()),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Returns whether Linux gives files made in `folder` and in `other_folder` the same access list, which both folders can have for the files in them. Their
/// groups may differ, because [`give_rights_of_folder`] can give that later.
#[cfg(target_os = "linux")]
pub(crate) fn makes_same_files(folder: &Path, other_folder: &Path) -> bool {
    use rustix::{fs::getxattr, io::Errno};

    let list_for_files = |path: &Path| {
        let mut list = vec![0_u8; LONGEST_ACCESS_LIST];
        match getxattr(path, "system.posix_acl_default", &mut *list) {
            Ok(length) => {
                list.truncate(length);
                Some(list)
            }
            // The folder has none, or the disk knows none.
            Err(Errno::NODATA | Errno::OPNOTSUPP) => Some(Vec::new()),
            Err(_) => None,
        }
    };
    list_for_files(folder).is_some_and(|known| list_for_files(other_folder) == Some(known))
}

/// Returns whether the system treats files made in both folders the same, as far as that is known. Access lists of macOS are not looked at.
#[cfg(not(target_os = "linux"))]
pub(crate) const fn makes_same_files(_folder: &Path, _other_folder: &Path) -> bool {
    true
}

/// Gives the new file at `temporary` the group that a new file in `folder` gets. Its owner and its bits do not depend on the folder.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
pub(crate) fn give_rights_of_folder(temporary: &Path, folder: &Path) -> io::Result<()> {
    let wanted = fs::metadata(folder)?;
    if wanted.permissions().mode() & GIVES_GROUP != 0 { chown(temporary, None, Some(wanted.gid())) } else { Ok(()) }
}

/// Opens the file at `path`, which is created when it is missing, to lock it. Unlike on Windows there is always a file or an error.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened.
pub(crate) fn open_lock_file(path: &Path) -> io::Result<Option<File>> {
    File::options().read(true).write(true).create(true).truncate(false).open(path).map(Some)
}

/// Returns whether `file` is the one at `path`.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can tell.
pub(crate) fn is_at(file: &File, path: &Path) -> io::Result<bool> {
    let known = file.metadata()?;
    match fs::metadata(path) {
        Ok(found) => Ok((found.dev(), found.ino()) == (known.dev(), known.ino())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Gives `file` the owner and the group in `wanted`, or the group alone when this user may not give files away. Returns whether it has both.
fn give_to_owner_of(file: &File, wanted: &fs::Metadata) -> bool {
    let Err(error) = fchown(file, Some(wanted.uid()), Some(wanted.gid())) else { return true };
    let group = fchown(file, None, Some(wanted.gid()));
    tracing::debug!(%error, ?group, "a saved file could not be given to its earlier owner");
    false
}

/// Waits until the disk has the new entry for `target` in its folder. The file is whole either way, so a failure is only logged.
pub(crate) fn sync_folder_of(target: &Path) {
    let folder = target.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    if let Err(error) = File::open(folder).and_then(|opened| opened.sync_all()) {
        tracing::warn!(%error, folder = %folder.display(), "a power failure now could bring back the earlier content of a saved file");
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/unit/whole_file/unix.rs"]
mod tests;
