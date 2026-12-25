//! Writing a file as a whole or not at all.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use crate::{FileVersion, PathDestination, SavesFolder, local_file_name::names_part_of_file, saves_folder::place_below, temporary_file::TemporaryFile};

#[cfg(windows)]
mod access_rights;
#[cfg(unix)]
pub(crate) mod unix;
#[cfg(windows)]
pub(crate) mod windows;

#[cfg(unix)]
pub(crate) use crate::whole_file::unix as system;
#[cfg(windows)]
pub(crate) use crate::whole_file::windows as system;

/// What has to be where a file goes, right before it is put there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedFile<'content> {
    /// A file with any content, or nothing.
    Anything,
    /// Nothing.
    Nothing,
    /// A file that holds this.
    Holding(&'content [u8]),
}

/// How a save ended that could be called off until the end ([`write_whole_file_if_allowed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckedSave {
    /// The new file is in its place.
    InPlace,
    /// Something else than the expected is there. Everything is as it was.
    Unexpected,
    /// The last check refused it, for this reason. Everything is as it was.
    Refused(String),
}

/// What decides at the end of a save, once the new content is on the disk, whether it takes its place.
#[derive(Clone, Copy)]
struct LastLook<'look> {
    /// What has to be there.
    expected: ExpectedFile<'look>,
    /// Returns why the file may not be written any more, if so.
    check: &'look dyn Fn() -> Result<(), String>,
}

impl<'look> LastLook<'look> {
    /// Returns the look of a save that nothing but the content `expected` can call off.
    const fn at(expected: ExpectedFile<'look>) -> Self {
        Self { expected, check: &|| Ok(()) }
    }
}

/// Gives the file at `path` the content `content`, or creates it. This blocks, so it belongs on a background thread.
///
/// - The content goes to a temporary file beside the file. Once it is on the disk it is read again and compared, the name of the temporary file gets a mark
///   that says so, and only then it takes the place of the earlier file. So everybody sees either the earlier file or the new one, as a whole.
/// - On Windows there can be no file under the name `path` for a moment before this returns, because the system's own renaming has such a gap now and then.
///   After that the new file is there.
/// - When a power failure or the end of this process cuts the save off, the temporary file stays. [`UnfinishedSave`](crate::UnfinishedSave) finds it and
///   finishes the save. No [`FolderWatch`](crate::FolderWatch) reports it.
/// - When `path` is a link, the file that it leads to is written, over however many links. When there is nothing yet where it leads, the file is created there.
/// - The file keeps its permission bits on Linux and macOS, and its access rights, attributes, streams and time of creation on Windows. On Linux and macOS it
///   also keeps its owner and group as far as this user may give files to them; otherwise the new file belongs to this user. Further access lists and extended
///   attributes are not kept there.
/// - When the file has several names (hard links), only the one at `path` gets the new content. The others keep the earlier one.
///
/// # Errors
///
/// Returns why the file could not be written: it is protected against writing, it is something else than a file, its name is that of a part of a file on
/// Windows, its links lead to each other, the disk does not give back what was written, or what the operating system reported. Then everything is as it was.
pub fn write_whole_file(path: &Path, content: &[u8]) -> io::Result<()> {
    save(None, path, content, LastLook::at(ExpectedFile::Anything)).map(drop)
}

/// Does what [`write_whole_file`] does, with the temporary file in `saves` when the file is in its root or below it. Elsewhere, in Git's own data and in the
/// hidden folder of a solution, and when `saves` is missing, cannot be written, is a link or would give the file something else than its own folder does, such
/// as no encryption, the temporary file is beside the file. It is there as well when the way through `saves` fails, for example because that is on another
/// disk, or because nobody may give the file the rights that only the system gives to one made in its folder.
///
/// # Errors
///
/// Returns what [`write_whole_file`] returns.
pub fn write_whole_file_through(saves: &SavesFolder, path: &Path, content: &[u8]) -> io::Result<()> {
    save(Some(saves), path, content, LastLook::at(ExpectedFile::Anything)).map(drop)
}

/// Does what [`write_whole_file_through`] does, or [`write_whole_file`] without `saves`, but only when the file still holds `expected` once the new content is
/// on the disk. Returns whether it did. When it did not, because the file is gone or another program has written it meanwhile, everything is as it was.
///
/// On Windows nobody can write the file between that look and the moment the new one takes its place, unless somebody has it open for writing already or the
/// disk cannot do this. Elsewhere a moment is left, which is too short to notice.
///
/// # Errors
///
/// Returns what [`write_whole_file`] returns.
pub fn replace_whole_file(saves: Option<&SavesFolder>, path: &Path, (expected, content): (&[u8], &[u8])) -> io::Result<bool> {
    save(saves, path, content, LastLook::at(ExpectedFile::Holding(expected))).map(|saved| saved == CheckedSave::InPlace)
}

/// Does what [`write_whole_file_through`] does, or [`write_whole_file`] without `saves`, but asks again once the new content is on the disk, right before it
/// takes its place: only while `expected` is there, and `check` returns no reason against it, is the file written. Otherwise everything is as it was. What
/// `check` asks can change on other threads until then, such as what an agent may do (FILECMD-052).
///
/// What [`replace_whole_file`] says about others who write the file at the same moment holds here too. A file that somebody makes where there was nothing can
/// be replaced only in the moment between that look and the renaming, which is too short to notice.
///
/// # Errors
///
/// Returns what [`write_whole_file`] returns.
pub fn write_whole_file_if_allowed(
    saves: Option<&SavesFolder>,
    path: &Path,
    content: &[u8],
    expected: ExpectedFile<'_>,
    check: &dyn Fn() -> Result<(), String>,
) -> io::Result<CheckedSave> {
    save(saves, path, content, LastLook { expected, check })
}

/// Puts a new file with the content `content` at `path`, in place of one that is there, for a file of Rustide's own that it can do without.
///
/// Everybody sees the earlier file or the new one as a whole, as with [`write_whole_file`], and with the same gap on Windows. But this does not wait for the
/// disk, so a power failure can leave a damaged file. The new file keeps nothing of the earlier one, and a link at `path` is replaced and not followed.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be written. Then everything is as it was.
pub fn put_whole_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let temporary = TemporaryFile::create_beside(path, None, content)?;
    File::options().write(true).open(temporary.path())?.write_all(content)?;
    temporary.put_in_place(path)
}

/// Gives the file at `path` the content `content`, with the temporary file in `saves` if possible, unless `look` calls it off at the end.
///
/// # Errors
///
/// Returns why the file could not be written. Then everything is as it was.
fn save(saves: Option<&SavesFolder>, path: &Path, content: &[u8], look: LastLook<'_>) -> io::Result<CheckedSave> {
    let running = RunningSave::start(path, content, saves)?;
    let is_in_folder = saves.is_some_and(|folder| running.temporary.path().starts_with(folder.path()));
    match running.finish(content, look) {
        // A save that fails has changed nothing and left nothing, so it can begin anew.
        Err(error) if is_in_folder => {
            tracing::debug!(%error, path = %path.display(), "a file is saved again with the temporary file beside it");
            save(None, path, content, look)
        }
        finished => finished,
    }
}

/// A save on its way, step by step. Dropping it before the end deletes what it has made.
#[derive(Debug)]
#[must_use]
pub(crate) struct RunningSave {
    /// The file that is saved, behind all links.
    pub(crate) target: PathBuf,
    /// The file as it was, open with every right that writing it anew needs, until the new one is like it. A new file has none.
    pub(crate) earlier: Option<File>,
    /// The new file.
    pub(crate) temporary: TemporaryFile,
}

impl RunningSave {
    /// Creates the temporary file for giving the file at `path` the content `content`, in `saves` if possible.
    ///
    /// # Errors
    ///
    /// Returns why the file cannot be written, as far as that is known by now.
    pub(crate) fn start(path: &Path, content: &[u8], saves: Option<&SavesFolder>) -> io::Result<Self> {
        let target = file_behind_links(path)?;
        // Windows would take what comes before the colon in the name of the temporary file for that of another file, which nobody would delete.
        if names_part_of_file(&target) {
            return Err(io::Error::new(io::ErrorKind::InvalidFilename, "a name with a colon is that of a part of a file"));
        }
        let (earlier, old) = match fs::metadata(&target) {
            Ok(metadata) => {
                check_is_writable_file(&metadata)?;
                (Some(system::open_for_replacing(&target)?), Some(fs::read(&target)?))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (None, None),
            Err(error) => return Err(error),
        };
        let temporary = match saves.and_then(|folder| create_in(folder, &target, old.as_deref(), content)) {
            Some(created) => created,
            None => TemporaryFile::create_beside(&target, old.as_deref(), content)?,
        };
        Ok(Self { target, earlier, temporary })
    }

    /// Writes `content` into the temporary file, makes that like the earlier file in everything else, and waits until it is on the disk.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when one of these is not possible.
    pub(crate) fn write(&mut self, content: &[u8]) -> io::Result<()> {
        if let Some(earlier) = self.earlier.take() {
            return system::write_like(&earlier, &self.target, self.temporary.path(), content);
        }
        let folder = self.target.parent().unwrap_or_else(|| Path::new(""));
        if self.temporary.path().parent() != Some(folder) {
            system::give_rights_of_folder(self.temporary.path(), folder)?;
        }
        let mut file = File::options().write(true).open(self.temporary.path())?;
        file.write_all(content)?;
        file.sync_all()
    }

    /// Reads the temporary file again and, when it holds `content`, marks it as complete.
    ///
    /// # Errors
    ///
    /// Returns an error when the disk gives back something else, and the error of the operating system when the file cannot be read or marked.
    pub(crate) fn mark_complete(&mut self, content: &[u8]) -> io::Result<()> {
        if !self.temporary.holds(content)? {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the disk does not give back what was written to it"));
        }
        self.temporary.mark_complete()
    }

    /// Leaves everything on the disk as it is, as a crash does. The save counts as running until the result is dropped.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn leave(self) -> Option<File> {
        self.temporary.release()
    }

    /// Takes all steps that are left, the last one only when `look` finds nothing against it.
    ///
    /// # Errors
    ///
    /// Returns why one of them was not possible.
    fn finish(mut self, content: &[u8], look: LastLook<'_>) -> io::Result<CheckedSave> {
        self.write(content)?;
        self.mark_complete(content)?;
        let unchanged = match look.expected {
            ExpectedFile::Holding(wanted) => {
                let Some(file) = open_if_it_holds(&self.target, wanted)? else { return Ok(CheckedSave::Unexpected) };
                Some(file)
            }
            ExpectedFile::Anything | ExpectedFile::Nothing => None,
        };
        if let Err(reason) = (look.check)() {
            return Ok(CheckedSave::Refused(reason));
        }
        // This takes no time, unlike reading a file, so it comes last.
        if look.expected == ExpectedFile::Nothing && self.target.try_exists()? {
            return Ok(CheckedSave::Unexpected);
        }
        match unchanged {
            Some(file) => self.temporary.put_in_place_of(file, &self.target)?,
            None => self.temporary.put_in_place(&self.target)?,
        }
        #[cfg(unix)]
        system::sync_folder_of(&self.target);
        Ok(CheckedSave::InPlace)
    }
}

/// Returns the file at `target`, open so that nobody writes it as far as the operating system can do that, or `None` when it does not hold `expected` or is
/// gone.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be read.
fn open_if_it_holds(target: &Path, expected: &[u8]) -> io::Result<Option<File>> {
    let file = match system::open_without_writers(target) {
        Ok(opened) => opened,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let is_expected = FileVersion::read(&file)?.content() == expected;
    Ok(is_expected.then_some(file))
}

/// Creates the temporary file for `target`, which holds `old` or is a new one, in `saves`, or returns `None` when it has to be elsewhere.
fn create_in(saves: &SavesFolder, target: &Path, old: Option<&[u8]>, content: &[u8]) -> Option<TemporaryFile> {
    let place = place_below(saves.root(), target)?;
    if !saves.is_usable() || !system::makes_same_files(saves.path(), target.parent()?) {
        return None;
    }
    TemporaryFile::create_in(saves.path(), &place, old, content)
        .inspect_err(|error| tracing::debug!(%error, folder = %saves.path().display(), "a temporary file goes beside its file"))
        .ok()
}

/// Returns `path`, or where it leads when it is a link. Links on the way to its folder need no attention, because the new file takes the same way.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can say where the link leads.
pub(crate) fn file_behind_links(path: &Path) -> io::Result<PathBuf> {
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
