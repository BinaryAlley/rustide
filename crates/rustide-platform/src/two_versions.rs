//! The [`TwoVersions`] type.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use crate::whole_file::system::sync_folder_of;
use crate::{
    ChoiceOutcome, FileVersion, SaveRecovery, SavedVersion, UnfinishedSave,
    marked_name::marked_name,
    replace_whole_file,
    temporary_file::{is_short_enough, kept_temporary_path, remove_temporary_file},
};

/// How many names are tried for the version that was not chosen. As many files with such names mean that something else is wrong.
const MOST_NAMES: u32 = 10_000;

/// The two versions of a file whose save was cut off and which something else has changed since: the file as it is, and the text that was being saved. Both
/// stay on the disk until the user has chosen one (FILECMD-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwoVersions {
    /// The save.
    save: UnfinishedSave,
    /// The file as it is.
    current: FileVersion,
    /// The text that was being saved.
    new: FileVersion,
}

impl TwoVersions {
    /// Creates the choice between `current` and `new` for the file of `save`.
    pub(crate) const fn new(save: UnfinishedSave, current: FileVersion, new: FileVersion) -> Self {
        Self { save, current, new }
    }

    /// Returns the file.
    pub fn target(&self) -> &Path {
        self.save.target()
    }

    /// Returns one of the versions.
    pub const fn version(&self, version: SavedVersion) -> &FileVersion {
        match version {
            SavedVersion::Current => &self.current,
            SavedVersion::New => &self.new,
        }
    }

    /// Returns what has become of the save by now, as it was when these versions were found: the same two versions or others, or that there is nothing to
    /// choose any more. This blocks, so it belongs on a background thread.
    pub fn look_again(&self) -> SaveRecovery {
        self.save.recover()
    }

    /// Returns whether `other` is about the same save, whatever the file holds.
    pub fn is_same_save(&self, other: &Self) -> bool {
        self.save.temporary_path() == other.save.temporary_path() && self.save.target() == other.save.target()
    }

    /// Makes `version` the file and gives the other one up. That gets a name beside the file that a person understands, such as `Shelf (not chosen).cs`, and
    /// `discard` takes it from there, such as to the recycle bin, which then can bring it back to where it is found.
    ///
    /// At every moment both versions are on the disk until `discard` has the other one. When `discard` fails, that one is hidden again under the name of a
    /// temporary file, and neither a later save nor [`UnfinishedSave`] takes it for its own. When Rustide ends before that, it keeps its readable name. This
    /// blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the version could not be made the file. Then both are as they were, and `discard` was not called.
    pub fn choose(&self, version: SavedVersion, discard: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<ChoiceOutcome> {
        let Some((target, held)) = self.as_seen()? else { return Ok(ChoiceOutcome::Outdated) };
        let temporary_path = self.save.temporary_path();
        let other = match version {
            SavedVersion::New => {
                let other = name_beside(&target, &target, &self.current)?;
                match replace_whole_file(None, &target, (self.current.content(), self.new.content())) {
                    Ok(true) => {}
                    Ok(false) => {
                        remove_name(&other);
                        return Ok(ChoiceOutcome::Outdated);
                    }
                    Err(error) => {
                        remove_name(&other);
                        return Err(error);
                    }
                }
                if let Err(error) = remove_temporary_file(temporary_path, held) {
                    // The file holds that text now, so the save only has to be finished, which the next search for such saves does.
                    tracing::warn!(%error, path = %temporary_path.display(), "a temporary file could not be deleted");
                }
                other
            }
            SavedVersion::Current => {
                let other = name_beside(temporary_path, &target, &self.new)?;
                if let Err(error) = remove_temporary_file(temporary_path, held) {
                    remove_name(&other);
                    return Err(error);
                }
                other
            }
        };
        if let Err(error) = discard(&other) {
            tracing::debug!(%error, path = %other.display(), "the version that was not chosen stays");
            return Ok(ChoiceOutcome::Kept { path: hide(other, temporary_path) });
        }
        Ok(ChoiceOutcome::Discarded)
    }

    /// Returns the file behind all links and the temporary one, open so that it counts as in use, or `None` when one of them does not hold any more what the
    /// user has seen.
    ///
    /// # Errors
    ///
    /// Returns why nobody can tell, or that no save may go to the file.
    fn as_seen(&self) -> io::Result<Option<(PathBuf, File)>> {
        let Some(held) = self.save.open_if_unused()? else { return Ok(None) };
        let target = self.save.checked_target()?;
        let present = match File::open(&target).and_then(|file| FileVersion::read(&file)) {
            Ok(present) => present,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let is_as_seen = present.content() == self.current.content() && FileVersion::read(&held)?.content() == self.new.content();
        Ok(is_as_seen.then_some((target, held)))
    }
}

/// Gives the file at `source`, which holds `version`, a second name beside `target` that says that it was not chosen, and returns that. No other file is
/// replaced.
///
/// # Errors
///
/// Returns why that was not possible. Then nothing is left of it.
fn name_beside(source: &Path, target: &Path, version: &FileVersion) -> io::Result<PathBuf> {
    let name = target.file_name().ok_or(io::ErrorKind::InvalidFilename)?;
    for number in 1..=MOST_NAMES {
        let mark = if number == 1 { " (not chosen)".to_owned() } else { format!(" (not chosen {number})") };
        let path = target.with_file_name(marked_name(name, &mark, is_short_enough));
        let named = match fs::hard_link(source, &path) {
            Err(error) if !matches!(error.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound) => {
                // Some disks know only one name for a file, and the source can be on another disk.
                write_new_file(&path, version.content())
            }
            linked => linked,
        };
        match named {
            Ok(()) => {
                #[cfg(unix)]
                sync_folder_of(&path);
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Creates the file at `path` with `content` and waits until it is on the disk.
///
/// # Errors
///
/// Returns why that was not possible, such as that there is a file. Then nothing of this one is left.
fn write_new_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = File::options().write(true).create_new(true).open(path)?;
    file.write_all(content).and_then(|()| file.sync_all()).inspect_err(|_| remove_name(path))
}

/// Deletes the name `path` again, which was just given to a version that has another one too.
fn remove_name(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        tracing::warn!(%error, path = %path.display(), "a second copy of a file could not be deleted");
    }
}

/// Gives the file at `path` the name of a temporary file where `temporary_path` was, or else beside it, and returns where it is now.
fn hide(path: PathBuf, temporary_path: &Path) -> PathBuf {
    for hidden in [kept_temporary_path(temporary_path), kept_temporary_path(&path)] {
        match fs::rename(&path, &hidden) {
            Ok(()) => return hidden,
            Err(error) => tracing::debug!(%error, path = %path.display(), "a file could not be hidden"),
        }
    }
    path
}
