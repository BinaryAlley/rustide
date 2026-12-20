//! The [`UnfinishedSave`] type.

use std::{
    fs::{self, DirEntry, File},
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[cfg(unix)]
use crate::whole_file::system::sync_folder_of;
use crate::{
    FileVersion, SaveRecovery, SavesFolder, TwoVersions, is_same_path, replace_whole_file,
    save_note::{NotedName, SaveNote, read_place},
    saves_folder::place_below,
    temporary_file::{COMPLETE_FOLDER, PROGRESS_FOLDER, remove_temporary_file},
    whole_file::{file_behind_links, system::open_if_unused},
    write_whole_file,
};

/// A temporary file that a save has left on the disk: the save was cut off, or is still running (FILECMD-042).
///
/// Its name says which file it is for, what that held when the save began, and the length and checksum of the new text, so that [`Self::finish`] can go on as
/// if nothing had happened. Somebody else can have made such a file too, so it only becomes a file where a save may go: in the folder that it is found for, and
/// neither in Git's own data nor in a folder named `.rt` (FILECMD-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfinishedSave {
    /// The folder that the file has to be in or below.
    root: PathBuf,
    /// The file that was being saved, as the name of the temporary one says it.
    target: PathBuf,
    /// Whether the name says it as Rustide does, so that it cannot lead out of the folder by itself.
    is_place_valid: bool,
    /// The temporary file.
    temporary_path: PathBuf,
    /// When that was written last.
    modified: SystemTime,
    /// What the name says about the save.
    note: SaveNote,
    /// Whether the name says that the new text was checked.
    is_marked_complete: bool,
}

impl UnfinishedSave {
    /// Returns the saves whose temporary files lie beside their files in `folder`, the newest first. Folders below it are not looked into.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the folder cannot be read.
    pub fn in_folder(folder: &Path) -> io::Result<Vec<Self>> {
        // Beside a file its place is nothing but its name.
        Self::find(folder, folder, |written| read_place(written).filter(|place| place.components().count() == 1))
    }

    /// Returns the saves whose temporary files are in `saves`, the newest first, also those that [`Self::finish`] refuses because somebody has made a name that
    /// leads where no save may go. There are none when the folder is missing, is a link or is behind one.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the folder cannot be read.
    pub fn in_saves_folder(saves: &SavesFolder) -> io::Result<Vec<Self>> {
        if saves.is_usable() { Self::find(saves.path(), saves.root(), read_place) } else { Ok(Vec::new()) }
    }

    /// Returns the saves of the file at `path`, or of the one that it leads to when it is a link, whose temporary files lie beside it, the newest first. The
    /// file and its folder can be missing.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the folder cannot be read or nobody can say where the link leads.
    pub fn of_file(path: &Path) -> io::Result<Vec<Self>> {
        let target = file_behind_links(path)?;
        let folder = target.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let mut saves = match Self::in_folder(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            found => found?,
        };
        let name = target.file_name().map(Path::new);
        saves.retain(|save| save.target.file_name().zip(name).is_some_and(|(own, wanted)| is_same_path(Path::new(own), wanted)));
        Ok(saves)
    }

    /// Returns the file that was being saved. It is only for naming it as long as [`Self::finish`] has not said that a save may go there.
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Returns where the temporary file is.
    pub fn temporary_path(&self) -> &Path {
        &self.temporary_path
    }

    /// Returns when the temporary file was written last, which tells the newest of several saves of one file.
    pub const fn modified(&self) -> SystemTime {
        self.modified
    }

    /// Returns whether there was no file yet when the save began.
    pub const fn is_for_new_file(&self) -> bool {
        self.note.is_for_new_file()
    }

    /// Returns whether the new text had been read again and found complete before the save was cut off. A text can be complete without that.
    pub const fn is_marked_complete(&self) -> bool {
        self.is_marked_complete
    }

    /// Finishes the save if that loses nothing: the new text is complete, and the file is missing, is as it was when the save began, or holds the new text
    /// already. This tries it once and can be called again. It blocks, so it belongs on a background thread.
    ///
    /// Nobody can tell a file that was deleted on purpose from one that the save itself has left missing, so it comes back.
    ///
    /// # Errors
    ///
    /// Returns why a save was not finished that should be: it names a file where no save may go, the file is protected against writing, or what the operating
    /// system reported. Then everything is as it was.
    pub fn finish(&self) -> io::Result<SaveRecovery> {
        match self.try_to_finish() {
            // The file has come back or was changed just now, so it has to be compared first.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => self.try_to_finish(),
            tried => tried,
        }
    }

    /// Does what [`Self::finish`] does, with an error as [`SaveRecovery::Failed`].
    pub fn recover(&self) -> SaveRecovery {
        self.finish().unwrap_or_else(|error| SaveRecovery::Failed { reason: error.to_string() })
    }

    /// Returns the file that was being saved after following links.
    ///
    /// # Errors
    ///
    /// Returns an error when no save may go there.
    pub(crate) fn checked_target(&self) -> io::Result<PathBuf> {
        let place = if self.is_place_valid { place_below(&self.root, &self.target) } else { None };
        place.map(|found| self.root.join(found)).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "its name leads out of the folder, or to a file of Git or Rustide itself, where no save is finished")
        })
    }

    /// Returns the temporary file, open so that it counts as in use, or `None` when it is gone or somebody else uses it.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it cannot be opened.
    pub(crate) fn open_if_unused(&self) -> io::Result<Option<File>> {
        open_if_unused(&self.temporary_path).or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(None) } else { Err(error) })
    }

    /// Does what [`Self::finish`] does. The error is of the kind [`io::ErrorKind::AlreadyExists`] when the file was missing and has come
    /// back meanwhile, or was changed.
    fn try_to_finish(&self) -> io::Result<SaveRecovery> {
        let held = match open_if_unused(&self.temporary_path) {
            Ok(Some(file)) => file,
            Ok(None) => return Ok(SaveRecovery::StillRunning),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(SaveRecovery::Gone),
            Err(error) => return Err(error),
        };
        let target = self.checked_target()?;
        let new = FileVersion::read(&held)?;
        if !self.note.is_whole(new.content()) {
            return Ok(SaveRecovery::Incomplete);
        }
        match File::open(&target).and_then(|file| FileVersion::read(&file)) {
            Ok(current) if self.note.is_made_for(current.content()) => {
                if !replace_whole_file(None, &target, (current.content(), new.content()))? {
                    return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the file was changed again and again while its save was being finished"));
                }
            }
            Ok(current) if current.content() == new.content() => {}
            Ok(current) => return Ok(SaveRecovery::Changed(TwoVersions::new(self.clone(), current, new))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.create(&target, new.content())?,
            Err(error) => return Err(error),
        }
        remove_temporary_file(&self.temporary_path, held)?;
        Ok(SaveRecovery::Finished)
    }

    /// Gives the temporary file, which holds `new`, the name `target` as well, where there is no file.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::AlreadyExists`] when there is a file now, and otherwise why none could be made.
    fn create(&self, target: &Path, new: &[u8]) -> io::Result<()> {
        match fs::hard_link(&self.temporary_path, target) {
            Ok(()) => {
                #[cfg(unix)]
                sync_folder_of(target);
                Ok(())
            }
            Err(error) if matches!(error.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound) => Err(error),
            // Some disks know only one name for a file, and the folder can be on another disk.
            Err(_) => write_whole_file(target, new),
        }
    }

    /// Returns the saves whose temporary files are directly in `folder`, the newest first. `place_in` reads the place of the file below `root` from a name.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the folder cannot be read.
    fn find(folder: &Path, root: &Path, place_in: impl Fn(&str) -> Option<PathBuf>) -> io::Result<Vec<Self>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder)? {
            found.extend(Self::read_entry(&entry?, root, &place_in));
        }
        found.sort_by(|one, other| other.modified.cmp(&one.modified).then_with(|| one.temporary_path.cmp(&other.temporary_path)));
        Ok(found)
    }

    /// Returns the save that `entry` is the temporary file of, or the folder around it. A save that is running can end meanwhile, and then there is none.
    fn read_entry(entry: &DirEntry, root: &Path, place_in: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let name = entry.file_name();
        let noted = SaveNote::read(name.to_str()?)?;
        let metadata = entry.metadata().ok()?;
        match noted {
            NotedName::File { note, is_complete, place } if metadata.is_file() => {
                let valid_place = place_in(place);
                Some(Self {
                    root: root.to_path_buf(),
                    is_place_valid: valid_place.is_some(),
                    target: root.join(valid_place.unwrap_or_else(|| PathBuf::from(place))),
                    temporary_path: entry.path(),
                    modified: metadata.modified().ok()?,
                    note,
                    is_marked_complete: is_complete,
                })
            }
            NotedName::Folder(note) if metadata.is_dir() => {
                [(COMPLETE_FOLDER, true), (PROGRESS_FOLDER, false)].into_iter().find_map(|(state, is_marked_complete)| {
                    let folder = entry.path().join(state);
                    let temporary_path = first_file_below(&folder)?;
                    let modified = fs::symlink_metadata(&temporary_path).ok()?.modified().ok()?;
                    let target = root.join(temporary_path.strip_prefix(&folder).ok()?);
                    Some(Self { root: root.to_path_buf(), is_place_valid: true, target, temporary_path, modified, note, is_marked_complete })
                })
            }
            NotedName::File { .. } | NotedName::Folder(_) => None,
        }
    }
}

/// Returns a file in `folder` or in a folder below it, without following links. A save has only one there.
fn first_file_below(folder: &Path) -> Option<PathBuf> {
    if !fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir()) {
        return None;
    }
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).ok()?.flatten() {
            // What a link leads to does not count.
            let metadata = entry.metadata().ok()?;
            if metadata.is_file() {
                return Some(entry.path());
            }
            if metadata.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    None
}
