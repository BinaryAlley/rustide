//! The [`SolutionStateFolder`] type.

use std::{
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{self, BufReader, Read as _},
    iter,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::put_whole_file;

use crate::{
    SolutionStateError, SolutionStateLock, StateFileName,
    hidden_folder::{EntryKind, entry_kind, hidden_folder_in, in_the_way, prepare_hidden_folder},
    remembered_document::path_inside,
    state_key::{KEY_FILE_NAME, StateKey},
};

/// How many bytes the first line of a file has: the mark, 64 hexadecimal digits, and the end of the line.
const MARK_LINE_LENGTH: usize = 65;

/// The folder in which Rustide remembers things about one solution: `.rt/<name of the solution file>` beside it (SOLSTATE-001, ADR 0007).
///
/// Every file in it begins with a line that holds a mark, which only this user's Rustide on this computer can make. One without the right mark counts as not
/// there. Nothing is done through links. What goes wrong is no matter for the user: the log says it, once for each solution when something cannot be written.
///
/// Everything here but [`Self::new`] and [`Self::path`] asks the disk, so it runs on a background thread (AGENTS.md rule 24). Clones are cheap and stand for
/// the same folder.
#[derive(Debug, Clone)]
pub struct SolutionStateFolder {
    /// What the clones share.
    shared: Arc<SharedFolder>,
}

/// What all clones of a [`SolutionStateFolder`] share.
#[derive(Debug)]
struct SharedFolder {
    /// The folder that the solution file is in.
    solution_folder: PathBuf,
    /// The name of the solution file, or `None` when the path names none, so that nothing is remembered.
    solution_name: Option<OsString>,
    /// Where the folder is.
    path: PathBuf,
    /// The folder of the key.
    key_folder: PathBuf,
    /// Whether the log says already that something could not be written.
    is_failure_logged: AtomicBool,
}

impl SolutionStateFolder {
    /// Names the folder of the solution file at `solution_path`. Its files are marked with the key in `key_folder`. Neither folder has to exist, and nothing is
    /// created yet.
    pub fn new(solution_path: &Path, key_folder: &Path) -> Self {
        let solution_folder = solution_path.parent().unwrap_or(solution_path).to_path_buf();
        let solution_name = solution_path.file_name().map(OsStr::to_os_string);
        let path = hidden_folder_in(&solution_folder).join(solution_name.as_deref().unwrap_or_default());
        let shared = SharedFolder { solution_folder, solution_name, path, key_folder: key_folder.to_path_buf(), is_failure_logged: AtomicBool::new(false) };
        Self { shared: Arc::new(shared) }
    }

    /// Returns where the folder is.
    pub fn path(&self) -> &Path {
        &self.shared.path
    }

    /// Returns the path of the solution file.
    pub fn solution_path(&self) -> PathBuf {
        self.shared.solution_folder.join(self.shared.solution_name.as_deref().unwrap_or_default())
    }

    /// Returns the content of `file`, or `None` when it is not there or its mark does not fit (SOLSTATE-005). The log says why.
    pub fn read(&self, file: &StateFileName) -> Option<Vec<u8>> {
        self.read_at_most(file, u64::MAX)
    }

    /// Returns the content of `file` as [`Self::read`] does, or `None` when it has more than `limit` bytes, of which no more are read then.
    pub fn read_at_most(&self, file: &StateFileName, limit: u64) -> Option<Vec<u8>> {
        self.read_marked(file, limit).unwrap_or_else(|error| {
            tracing::warn!(%error, path = %self.path_of(file).display(), "what is remembered about a solution cannot be read and counts as not there");
            None
        })
    }

    /// Marks `content` and puts it in the place of `file` in one step, with the folders and the key that it needs.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the file, a folder or the key cannot be written, or something in the folder is a link. Then the file is
    /// as it was.
    pub fn write(&self, file: &StateFileName, content: &[u8]) -> Result<(), SolutionStateError> {
        let key = self.key()?;
        let path = self.path_of(file);
        self.put(file, &path, &[key.mark_of_file(content).as_bytes(), b"\n", content].concat()).map_err(|error| self.unwritable(&path, &error))
    }

    /// Gives `file` the name `new_name` in one step, in place of a file that has it. Without `file` nothing happens.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the file cannot get the name, or something in the folder is a link.
    pub fn rename(&self, file: &StateFileName, new_name: &StateFileName) -> Result<(), SolutionStateError> {
        let new_path = self.path_of(new_name);
        let renamed = self.find_file(file).and_then(|found| {
            let Some(path) = found else { return Ok(()) };
            self.make_place_for(new_name, &new_path)?;
            unless_missing(fs::rename(path, &new_path))
        });
        renamed.map_err(|error| self.unwritable(&new_path, &error))
    }

    /// Deletes `file`, if it is there.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when it cannot be deleted, or something in the folder is a link.
    pub fn remove(&self, file: &StateFileName) -> Result<(), SolutionStateError> {
        let removed = self.find_file(file).and_then(|found| found.map_or(Ok(()), |path| unless_missing(fs::remove_file(path))));
        removed.map_err(|error| self.unwritable(&self.path_of(file), &error))
    }

    /// Returns the files directly in `folder`, such as `builds`, whether their marks fit or not. What a crash left of a file that was being written is among
    /// them, so that it can be deleted too.
    pub fn files_in(&self, folder: &StateFileName) -> Vec<StateFileName> {
        self.list(folder).unwrap_or_else(|error| {
            tracing::warn!(%error, path = %self.path_of(folder).display(), "what is remembered about a solution cannot be listed");
            Vec::new()
        })
    }

    /// Waits for the lock of this solution's folder, which other Rustide processes respect, and holds it until the result is dropped or the process ends. The
    /// other functions do not take it themselves; who looks and then writes does.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder or the file of the lock cannot be made, or something else has the name of one of them.
    pub fn lock(&self) -> Result<SolutionStateLock, SolutionStateError> {
        let taken = self.make_folder("").and_then(|()| SolutionStateLock::take(self.path()));
        taken.map_err(|error| self.unwritable(self.path(), &error))
    }

    /// Returns the keyed checksum of `value`, for what must not be written as it is, or `None` without a key.
    pub fn keyed_checksum(&self, value: &[u8]) -> Option<String> {
        self.key().ok().map(|key| key.checksum_of_value(value))
    }

    /// Returns the key, which is made when there is none.
    fn key(&self) -> Result<StateKey, SolutionStateError> {
        let folder = &self.shared.key_folder;
        StateKey::read_or_make(folder).map_err(|error| self.unwritable(&folder.join(KEY_FILE_NAME), &error))
    }

    /// Returns where the file or folder `name` is.
    fn path_of(&self, name: &StateFileName) -> PathBuf {
        let mut path = self.path().to_path_buf();
        path.extend(name.parts());
        path
    }

    /// Returns whether the file at `path`, written plainly, is inside the folder that the solution file is in, going by its name alone. The disk is not asked.
    pub fn is_beside(&self, path: &Path) -> bool {
        path_inside(path, &self.shared.solution_folder).is_some()
    }

    /// Returns the folder that the solution file is in.
    pub(crate) fn solution_folder(&self) -> &Path {
        &self.shared.solution_folder
    }

    /// Returns the name of the solution file.
    fn solution_name(&self) -> io::Result<&OsStr> {
        self.shared.solution_name.as_deref().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path of the solution names no file"))
    }

    /// Returns the content of `file`, or `None` when it is not there, has more than `limit` bytes or its mark does not fit.
    fn read_marked(&self, file: &StateFileName, limit: u64) -> io::Result<Option<Vec<u8>>> {
        let Some(path) = self.find_file(file)? else { return Ok(None) };
        let Some(key) = StateKey::read(&self.shared.key_folder)? else { return Ok(None) };
        let mut opened = match File::open(&path) {
            Ok(opened) => BufReader::new(opened),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut line = [0; MARK_LINE_LENGTH];
        let has_line = match opened.read_exact(&mut line) {
            Ok(()) => line.ends_with(b"\n"),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => false,
            Err(error) => return Err(error),
        };
        // What does not begin like one of our files is not read to its end, however long it is.
        if has_line {
            let mut content = Vec::new();
            opened.take(limit.saturating_add(1)).read_to_end(&mut content)?;
            let is_whole = u64::try_from(content.len()).is_ok_and(|length| length <= limit);
            if is_whole && line.strip_suffix(b"\n") == Some(key.mark_of_file(&content).as_bytes()) {
                return Ok(Some(content));
            }
        }
        tracing::info!(path = %path.display(), "this computer did not write this file, or it is damaged or too long, so it counts as not there");
        Ok(None)
    }

    /// Puts `marked` at `path`, where `file` is.
    fn put(&self, file: &StateFileName, path: &Path, marked: &[u8]) -> io::Result<()> {
        self.make_place_for(file, path)?;
        put_whole_file(path, marked)
    }

    /// Makes the folder that `file` is in, and makes sure that there is nothing at `path`, where it is, but an ordinary file or nothing.
    fn make_place_for(&self, file: &StateFileName, path: &Path) -> io::Result<()> {
        self.make_folder(file.folder())?;
        if entry_kind(path)?.is_some_and(|kind| kind != EntryKind::File) { Err(in_the_way(path)) } else { Ok(()) }
    }

    /// Makes the solution's own folder and `below` in it, as far as they are missing.
    fn make_folder(&self, below: &str) -> io::Result<()> {
        prepare_hidden_folder(&self.shared.solution_folder, &Path::new(self.solution_name()?).join(below))
    }

    /// Returns where `file` is, or `None` when it is not there.
    ///
    /// # Errors
    ///
    /// Returns an error when it or a folder on the way to it is a link or something else than it should be, and that of the operating system when it cannot
    /// tell.
    fn find_file(&self, file: &StateFileName) -> io::Result<Option<PathBuf>> {
        self.find(file, EntryKind::File)
    }

    /// Returns where `name` is when it is a `wanted` one, or `None` when it is not there. The errors are those of
    /// [`Self::find_file`].
    fn find(&self, name: &StateFileName, wanted: EntryKind) -> io::Result<Option<PathBuf>> {
        let mut path = hidden_folder_in(&self.shared.solution_folder);
        for part in iter::once(self.solution_name()?).chain(name.parts().map(OsStr::new)) {
            match entry_kind(&path)? {
                Some(EntryKind::Folder) => path.push(part),
                Some(_) => return Err(in_the_way(&path)),
                None => return Ok(None),
            }
        }
        match entry_kind(&path)? {
            Some(kind) if kind == wanted => Ok(Some(path)),
            Some(_) => Err(in_the_way(&path)),
            None => Ok(None),
        }
    }

    /// Returns the files directly in `folder`.
    fn list(&self, folder: &StateFileName) -> io::Result<Vec<StateFileName>> {
        let Some(path) = self.find(folder, EntryKind::Folder)? else { return Ok(Vec::new()) };
        let mut files = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if entry.metadata()?.is_file()
                && let Some(name) = entry.file_name().to_str()
                && let Ok(file) = StateFileName::try_new(format!("{}/{name}", folder.as_str()))
            {
                files.push(file);
            }
        }
        Ok(files)
    }

    /// Returns the error for what is at `path` and could not be written because of `error`. The log says it the first time (SOLSTATE-007).
    fn unwritable(&self, path: &Path, error: &io::Error) -> SolutionStateError {
        if !self.shared.is_failure_logged.swap(true, Ordering::Relaxed) {
            tracing::warn!(%error, path = %path.display(), "something about a solution cannot be remembered");
        }
        SolutionStateError::Unwritable { path: path.to_path_buf(), reason: error.to_string() }
    }
}

/// Returns `result`, where a file that somebody else took away meanwhile is no error.
fn unless_missing(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
}
