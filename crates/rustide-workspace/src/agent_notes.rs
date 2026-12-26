//! The [`AgentNotes`] type and the [`AgentNote`] values that it keeps.

use std::{
    fs::{self, File},
    io::{self, Read as _},
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::{Mutex, MutexGuard};
use rustide_platform::{PathDestination, create_private_folder, is_same_path, write_private_file};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::state_key::hexadecimal;

/// The name of the folder of the notes in Rustide's private folder.
const FOLDER_NAME: &str = "agent-changes";

/// How the name of a file with a note ends. Everything else in the folder, such as the temporary file of a write that was cut off, is no note.
const ENDING: &str = ".json";

/// The format that this Rustide reads and writes.
const FORMAT: u64 = 1;

/// How long a note can be, in bytes (MCPOPTIONS-067).
const LENGTH_LIMIT: u64 = 16 * 1_048_576;

/// What a note keeps from going on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteKind {
    /// Evaluating the projects of solutions (MCPOPTIONS-067).
    Projects,
    /// Reading a Git repository (GITBASE-103).
    Repository,
}

/// That an AI agent has written something. Every path in it was followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentNote {
    /// What the note is about.
    pub(crate) kind: NoteKind,
    /// The solution that was open, if one was, or the top folder of the repository.
    pub(crate) place: Option<PathBuf>,
    /// The folders of the files, or for a repository those that agents may use outside it. Without a place and a folder the note counts everywhere.
    pub(crate) folders: Vec<PathBuf>,
    /// The files, where they count only because nobody knows yet what the projects read, so that the note can go when that is known.
    pub(crate) files: Vec<PathBuf>,
}

/// A note that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundNote {
    /// The name of its file.
    pub(crate) name: String,
    /// What it says, or `None` when nobody can read that.
    pub(crate) note: Option<AgentNote>,
}

/// What somebody asks about: a solution or a repository, wherever its name leads.
#[derive(Debug, Clone)]
pub(crate) struct NotedPlace {
    /// The kind of the notes that count for it.
    kind: NoteKind,
    /// The solution file, or the top folder of the repository.
    path: PathBuf,
    /// The folders that the solution file is in: the one that it is named in, and the one where a link leads. A repository has none, because only what was
    /// noted for itself counts.
    folders: Vec<PathBuf>,
}

/// What AI agents have written, kept in Rustide's private folder until a person goes on (MCPOPTIONS-067).
///
/// Each note is a file of its own whose name comes from its kind and its content. So the same note is there once, however often it is made, several Rustides
/// never overwrite each other's, nothing has to be locked between them, and one that is damaged still says what it is about. All of this reads or writes the
/// disk, so it belongs on a background thread. Clones belong together: one that changes several notes takes a turn.
#[derive(Debug, Clone)]
pub(crate) struct AgentNotes {
    /// The folder of the notes, or `None` when the system names no private folder: then nothing can be noted.
    folder: Option<PathBuf>,
    /// Held while notes are made or taken away in this Rustide.
    turn: Arc<Mutex<()>>,
}

impl NoteKind {
    /// Returns the word for it in a note.
    const fn word(self) -> &'static str {
        match self {
            Self::Projects => "projects",
            Self::Repository => "repository",
        }
    }

    /// Returns what `word` stands for.
    fn from_word(word: &str) -> Option<Self> {
        [Self::Projects, Self::Repository].into_iter().find(|kind| kind.word() == word)
    }

    /// Returns whether the file `name` can hold a note of this kind. One whose name says no kind that this Rustide knows could be of any.
    fn may_be_in(self, name: &str) -> bool {
        name.ends_with(ENDING) && name.split_once('-').and_then(|(word, _)| Self::from_word(word)).is_none_or(|kind| kind == self)
    }
}

impl AgentNote {
    /// Returns the text of the note. The same note has the same text always.
    fn content(&self) -> Vec<u8> {
        let texts = |paths: &[PathBuf]| paths.iter().map(|path| Value::from(path.to_string_lossy())).collect::<Vec<_>>();
        let place = self.place.as_ref().map(|path| path.to_string_lossy());
        json!({ "kind": self.kind.word(), "format": FORMAT, "place": place, "folders": texts(&self.folders), "files": texts(&self.files) })
            .to_string()
            .into_bytes()
    }

    /// Reads the note with the text `content`, or returns `None` when it makes no sense to this Rustide.
    fn from_content(content: &[u8]) -> Option<Self> {
        let note: Value = serde_json::from_slice(content).ok()?;
        if note.get("format")?.as_u64()? != FORMAT {
            return None;
        }
        let paths = |name: &str| note.get(name)?.as_array()?.iter().map(|path| path.as_str().map(PathBuf::from)).collect::<Option<Vec<_>>>();
        let named = note.get("place")?;
        let place = if named.is_null() { None } else { Some(PathBuf::from(named.as_str()?)) };
        Some(Self { kind: NoteKind::from_word(note.get("kind")?.as_str()?)?, place, folders: paths("folders")?, files: paths("files")? })
    }

    /// Returns whether the note, which is of the kind of `place`, counts for it: that was open, or its folder is, contains or lies below one of the note's
    /// folders.
    fn counts_for(&self, place: &NotedPlace) -> bool {
        let is_everywhere = self.place.is_none() && self.folders.is_empty();
        let is_near = |folder: &PathBuf| place.folders.iter().any(|other| lies_in(folder, other) || lies_in(other, folder));
        is_everywhere || self.place.as_deref().is_some_and(|path| is_same_path(path, &place.path)) || self.folders.iter().any(is_near)
    }
}

impl NotedPlace {
    /// Returns the place of the solution at `path`. This reads the disk.
    pub(crate) fn of_solution(path: &Path) -> Self {
        let followed = follow(path);
        let folders = [path.parent().map(follow), followed.parent().map(Path::to_path_buf)].into_iter().flatten().collect();
        Self { kind: NoteKind::Projects, path: followed, folders }
    }

    /// Returns the place of the repository with the top folder `top_folder`. This reads the disk.
    pub(crate) fn of_repository(top_folder: &Path) -> Self {
        Self { kind: NoteKind::Repository, path: follow(top_folder), folders: Vec::new() }
    }

    /// Returns where the solution file or the repository is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl AgentNotes {
    /// Names the notes in `private_folder`, if the system names one. Nothing is created.
    pub(crate) fn new(private_folder: Option<&Path>) -> Self {
        Self { folder: private_folder.map(|folder| folder.join(FOLDER_NAME)), turn: Arc::default() }
    }

    /// Waits until nobody else in this Rustide makes notes or takes some away, and keeps it so until the returned value is dropped.
    pub(crate) fn take_turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock()
    }

    /// Keeps `note`, unless it is there already, and returns the name of its file. It is on the disk when this returns.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it cannot be written, and one of its own when there is no private folder.
    pub(crate) fn keep(&self, note: &AgentNote) -> io::Result<String> {
        let folder = self.folder.as_ref().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the system names no private folder"))?;
        let content = note.content();
        let name = name_of(note.kind, &content);
        let path = folder.join(&name);
        let is_there = || read_limited(&path).is_ok_and(|present| present.as_deref() == Some(content.as_slice()));
        if !is_there()
            && let Err(error) = create_private_folder(folder).and_then(|()| write_private_file(&path, &content))
            // Another Rustide can have made the same note at the same moment.
            && !is_there()
        {
            return Err(error);
        }
        Ok(name)
    }

    /// Returns the names of the notes that [`Self::notes_for`] finds.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::notes_for`] returns.
    pub(crate) fn names_for(&self, place: &NotedPlace) -> io::Result<Vec<String>> {
        self.notes_for(place).map(|notes| notes.into_iter().map(|found| found.name).collect())
    }

    /// Returns the notes that count for `place`, those among them that cannot be read, or that another version of Rustide has made.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when nobody can say which notes there are. A folder that is not there has none.
    pub(crate) fn notes_for(&self, place: &NotedPlace) -> io::Result<Vec<FoundNote>> {
        let Some(folder) = &self.folder else { return Ok(Vec::new()) };
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut notes = Vec::new();
        for entry in entries {
            let Ok(name) = entry?.file_name().into_string() else { continue };
            if place.kind.may_be_in(&name) {
                notes.extend(find_note(folder, name, place));
            }
        }
        Ok(notes)
    }

    /// Takes away the note in the file `name`, and returns whether it is gone. One that was gone already is fine, and the log tells of one that stays.
    pub(crate) fn remove(&self, name: &str) -> bool {
        let Some(path) = self.folder.as_ref().map(|folder| folder.join(name)) else { return true };
        match fs::remove_file(path) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => {
                tracing::warn!(%error, "a note about what an AI agent has written could not be removed");
                false
            }
        }
    }
}

/// Returns the note in the file `name` in `folder` if it counts for `place`. One that cannot be read or makes no sense counts everywhere, and one that was
/// taken away meanwhile nowhere.
fn find_note(folder: &Path, name: String, place: &NotedPlace) -> Option<FoundNote> {
    let content = match read_limited(&folder.join(&name)) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => None,
    };
    let note = content.and_then(|bytes| AgentNote::from_content(&bytes)).filter(|note| note.kind == place.kind);
    note.as_ref().is_none_or(|read| read.counts_for(place)).then_some(FoundNote { name, note })
}

/// Reads the file at `path`, or returns `None` when it is no file or longer than a note can be.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be read.
fn read_limited(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let metadata = fs::metadata(path)?;
    // Opening something else than a file, such as a pipe, could wait for ever.
    if !metadata.is_file() || metadata.len() > LENGTH_LIMIT {
        return Ok(None);
    }
    let mut content = Vec::new();
    File::open(path)?.take(LENGTH_LIMIT).read_to_end(&mut content)?;
    Ok(Some(content))
}

/// Returns the name of the file for a note of the kind `kind` with the text `content`.
fn name_of(kind: NoteKind, content: &[u8]) -> String {
    format!("{}-{}{ENDING}", kind.word(), hexadecimal(Sha256::digest(content)))
}

/// Returns where `path` leads, in the form in which paths are in notes: what is no text in a name is replaced, in all of them alike, so that such a path can
/// at most count too often. Where nobody can say, the path stays as it is named.
pub(crate) fn follow(path: &Path) -> PathBuf {
    let followed = PathDestination::of(path);
    let by_name = PathDestination::by_name(path);
    let reached = followed.path().or_else(|| by_name.path()).unwrap_or(path);
    PathBuf::from(reached.to_string_lossy().into_owned())
}

/// Returns whether `path` is `folder` or lies in it.
fn lies_in(path: &Path, folder: &Path) -> bool {
    PathDestination::by_name(path).lies_in(folder)
}

#[cfg(test)]
#[path = "../tests/unit/agent_notes.rs"]
mod tests;
