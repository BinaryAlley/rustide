//! The [`RememberedBookmarks`] type.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use crate::{
    SolutionStateError, SolutionStateFolder, SourcePosition, group_name,
    remembered_document::{full_path, path_inside},
    remembered_list::{read_list_at_most, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "bookmarks.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("bookmarks", "bookmarks");

/// How long the content of the file can be, in bytes. As many bookmarks as there can be fit in, with long paths.
const LENGTH_LIMIT: u64 = 64 * 1_048_576;

/// The most bookmarks of a solution (BOOKMARK-051).
pub const MOST_BOOKMARKS: usize = 20_000;

/// The most folders for bookmarks of a solution (BOOKMARK-051).
pub const MOST_BOOKMARK_FOLDERS: usize = 1_000;

/// The field with the path: relative to the solution's folder and with `/` for a file inside it, and the full one otherwise.
const PATH: &str = "path";
/// The field with the line, counted from one.
const LINE: &str = "line";
/// The field with the column, counted from one, which can be missing.
const COLUMN: &str = "column";
/// The field with the name of a bookmark.
const NAME: &str = "name";
/// The field that says whether a bookmark is on.
const IS_ENABLED: &str = "isEnabled";
/// The field with the name of the folder that a bookmark is in, which can be missing.
const IN_FOLDER: &str = "inFolder";
/// The field with the name of a folder, in an entry that is no bookmark.
const FOLDER: &str = "folder";

/// A bookmark that is kept with a solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedBookmark {
    /// The full path of its file, written plainly.
    pub path: PathBuf,
    /// Where it stands in the file on the disk.
    pub place: SourcePosition,
    /// Its name, which is one line.
    pub name: String,
    /// Whether the commands go to it.
    pub is_enabled: bool,
    /// The name of the folder that it is in, which is one of [`RememberedBookmarks::folders`].
    pub folder: Option<String>,
}

/// The bookmarks of a solution and their folders, as `bookmarks.json` in its state folder keeps them (SOLSTATE-013).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedBookmarks {
    /// The names of the folders, in their order. No two are the same, whatever their capitals.
    pub folders: Vec<String>,
    /// The bookmarks, in their order.
    pub bookmarks: Vec<RememberedBookmark>,
}

impl RememberedBookmarks {
    /// Returns whether there is nothing to keep.
    pub const fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.bookmarks.is_empty()
    }

    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. What makes no sense in the list and what is beyond
    /// the limits is left out, and so is a second bookmark on a line.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let listed = read_list_at_most(folder, FILE_NAME, KIND, LENGTH_LIMIT)?;
        let mut read = Self::default();
        let mut known = HashSet::new();
        for name in listed.iter().filter_map(folder_from_json) {
            if read.folders.len() < MOST_BOOKMARK_FOLDERS && known.insert(name.to_lowercase()) {
                read.folders.push(name.to_owned());
            }
        }
        let folders: HashSet<&str> = read.folders.iter().map(String::as_str).collect();
        let mut taken = HashSet::new();
        for mut bookmark in listed.iter().filter_map(|value| bookmark_from_json(value, folder.solution_folder())) {
            if read.bookmarks.len() == MOST_BOOKMARKS {
                break;
            }
            if taken.insert((bookmark.path.clone(), bookmark.place.line)) {
                bookmark.folder = bookmark.folder.filter(|name| folders.contains(name.as_str()));
                read.bookmarks.push(bookmark);
            }
        }
        Some(read)
    }

    /// Remembers these in `folder`, in place of what was remembered. Without any the file goes, and nothing is created (SOLSTATE-004). A bookmark whose path is
    /// no text is left out.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let folders = self.folders.iter().map(|name| json!({ FOLDER: name }));
        let bookmarks = self.bookmarks.iter().filter_map(|bookmark| bookmark_to_json(bookmark, folder.solution_folder()));
        write_list(folder, FILE_NAME, KIND, folders.chain(bookmarks).collect())
    }

    /// Adds `more` behind these: the folders that are not there yet, and the bookmarks on lines that have none, as far as there is room.
    pub fn append(&mut self, more: Self) {
        let mut known: HashSet<String> = self.folders.iter().map(|name| name.to_lowercase()).collect();
        for name in more.folders {
            if self.folders.len() < MOST_BOOKMARK_FOLDERS && known.insert(name.to_lowercase()) {
                self.folders.push(name);
            }
        }
        let mut taken: HashSet<(PathBuf, u32)> = self.bookmarks.iter().map(|bookmark| (bookmark.path.clone(), bookmark.place.line)).collect();
        for mut bookmark in more.bookmarks {
            if self.bookmarks.len() < MOST_BOOKMARKS && taken.insert((bookmark.path.clone(), bookmark.place.line)) {
                // The folder can be there already with other capitals.
                let written = bookmark.folder.map(|name| name.to_lowercase());
                bookmark.folder = written.and_then(|wanted| self.folders.iter().find(|name| name.to_lowercase() == wanted).cloned());
                self.bookmarks.push(bookmark);
            }
        }
    }
}

/// Returns the name of the folder that `value` holds, or `None` when it holds none that makes sense.
fn folder_from_json(value: &Value) -> Option<&str> {
    group_name(value.get(FOLDER)?.as_str()?)
}

/// Returns `bookmark` as it is remembered for the solution in `solution_folder`, or `None` when its path is no text.
fn bookmark_to_json(bookmark: &RememberedBookmark, solution_folder: &Path) -> Option<Value> {
    let path = path_inside(&bookmark.path, solution_folder).or_else(|| bookmark.path.to_str().map(str::to_owned))?;
    let mut fields = Map::new();
    fields.insert(PATH.to_owned(), json!(path));
    fields.insert(LINE.to_owned(), json!(bookmark.place.line));
    fields.extend(bookmark.place.column.map(|column| (COLUMN.to_owned(), json!(column))));
    fields.insert(NAME.to_owned(), json!(bookmark.name));
    fields.insert(IS_ENABLED.to_owned(), json!(bookmark.is_enabled));
    fields.extend(bookmark.folder.as_ref().map(|folder| (IN_FOLDER.to_owned(), json!(folder))));
    Some(Value::Object(fields))
}

/// Returns the bookmark that `value` holds for the solution in `solution_folder`, or `None` when its path, its line or its name makes no sense. The rest can be
/// missing.
fn bookmark_from_json(value: &Value, solution_folder: &Path) -> Option<RememberedBookmark> {
    let number = |field: &str| value.get(field).and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok()).filter(|number| *number > 0);
    Some(RememberedBookmark {
        path: full_path(value.get(PATH)?.as_str()?, solution_folder)?,
        place: SourcePosition { line: number(LINE)?, column: number(COLUMN) },
        name: group_name(value.get(NAME)?.as_str()?)?.to_owned(),
        is_enabled: value.get(IS_ENABLED).and_then(Value::as_bool).unwrap_or(true),
        folder: value.get(IN_FOLDER).and_then(Value::as_str).map(str::to_owned),
    })
}
