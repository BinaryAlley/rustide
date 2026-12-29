//! Giving a file or a folder another name in its folder without ever replacing what has that name (RENAME-037, FILEOP-074).

use std::{ffi::OsStr, fs, io, path::Path};

use crate::path_spelling::small_letter;

/// Gives the file or folder at `from` the path `to` in the same folder. Whatever has that name already stays, however late it appeared: the operating system
/// looks and renames in one step. Only the letter case may change, also on a disk where both names mean the same file (FILEOP-076).
///
/// On Windows a path of more than 260 characters has to begin with `\\?\`, as [`fs::canonicalize`] returns it.
///
/// # Errors
///
/// Returns an error of the kind [`io::ErrorKind::AlreadyExists`] when something has the new name, and otherwise that of the operating system, such as when the
/// file is not there or another program does not let it go. Nothing is changed then.
#[cfg(windows)]
#[expect(unsafe_code, reason = "renaming without replacing is a call into kernel32, which Rust can only make as unsafe code")]
pub fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;

    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let [from, to] = [from, to].map(|path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>());
    if [&from, &to].iter().any(|name| name.iter().filter(|unit| **unit == 0).count() > 1) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a path contains a NUL character"));
    }
    // Without a flag nothing is replaced, and nothing is copied to another drive.
    // SAFETY: both names end with a zero, live during the call and are only read.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Gives the file or folder at `from` the path `to` in the same folder. Whatever has that name already stays, however late it appeared: the operating system
/// looks and renames in one step. Only the letter case may change, also on a disk where both names mean the same file (FILEOP-076).
///
/// # Errors
///
/// Returns an error of the kind [`io::ErrorKind::AlreadyExists`] when something has the new name, and otherwise that of the operating system, such as when the
/// file is not there. Nothing is changed then.
#[cfg(unix)]
pub fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::{
        fs::{CWD, RenameFlags, renameat_with},
        io::Errno,
    };

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        // Where the letter case makes no difference, the file itself has the new name, and nothing else can.
        Err(Errno::EXIST) if !is_name_taken(from, to)? => fs::rename(from, to),
        // Some disks cannot look and rename in one step. A second name for the file is not given either when something has it.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            if fs::symlink_metadata(to).is_ok() && !is_name_taken(from, to)? {
                return fs::rename(from, to);
            }
            if fs::symlink_metadata(from)?.is_dir() {
                return rename_folder_over_own(from, to);
            }
            fs::hard_link(from, to)?;
            fs::remove_file(from).inspect_err(|_| {
                if let Err(error) = fs::remove_file(to) {
                    tracing::warn!(path = %to.display(), %error, "the second name of a file stays");
                }
            })
        }
        Err(error) => Err(error.into()),
    }
}

/// Gives the folder at `from` the path `to` on a disk that cannot look and rename in one step, and where a folder can have no second name. An empty folder
/// takes the new name first, which works only when nothing has it, and the rename may replace that one as long as it is empty.
///
/// # Errors
///
/// Returns the error of the operating system. Nothing is changed then.
#[cfg(unix)]
fn rename_folder_over_own(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    fs::rename(from, to).inspect_err(|_| {
        // It stays when somebody has put something in it.
        if let Err(error) = fs::remove_dir(to) {
            tracing::warn!(path = %to.display(), %error, "an empty folder with the new name stays");
        }
    })
}

/// Returns whether something else than the file at `from` has the path `to`, which lies in the same folder: a file, a folder, or a link wherever it leads.
/// Where the letter case makes no difference, the file itself does not count under another spelling of its name. This reads the disk, so it belongs on a
/// background thread.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can tell.
pub fn is_name_taken(from: &Path, to: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let (Some(old), Some(new), Some(folder)) = (from.file_name(), to.file_name(), to.parent()) else { return Ok(true) };
    if !differ_in_letter_case_only(old, new) {
        return Ok(true);
    }
    // The disk finds something by the new name. It is the file itself unless an entry is spelled just like that.
    for entry in fs::read_dir(folder)? {
        if entry?.file_name() == new {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns whether `old` and `new` are different names that are the same without their letter case.
fn differ_in_letter_case_only(old: &OsStr, new: &OsStr) -> bool {
    let [old_letters, new_letters] = [old, new].map(|name| name.to_str().map(|text| text.chars().map(small_letter).collect::<String>()));
    old != new && old_letters.is_some() && old_letters == new_letters
}
