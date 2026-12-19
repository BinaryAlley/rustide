//! The [`ResultRows`] type.

use std::{
    ops::Range,
    path::{Component, PathBuf},
    sync::Arc,
};

use rustide_platform::normalize_lexically;
use rustide_user_interface::ListRows;
use rustide_workspace::SourcePosition;

use crate::{
    block_list::BlockList,
    path_key::PathKey,
    result_list::{FollowedPlaces, to_number},
    result_row_key::ResultRowKey,
    search_result::SearchResult,
    searched_file::FoundFile,
};

/// The results of a search at one moment, grouped by path and file (FINDFILES-033): the folder that all files share, the folders below it and the files, each
/// with the results in it under it.
///
/// A clone shares the results. Adding a file costs the same however many there are, and so does finding a row, but for a search that grows with the logarithm
/// of their number.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResultRows {
    /// The files that have results, in their order.
    files: BlockList<ListedFile>,
    /// The folders that they lie in, in the order of their rows. Those of the first file are all here, also the ones above the shared folder, which have no
    /// row.
    folders: BlockList<ListedFolder>,
    /// The indexes of the folders that the last file lies in, the outermost first.
    open_folders: Vec<usize>,
    /// How many folders all files share.
    shared_depth: usize,
    /// How many results there are.
    count: usize,
    /// The id of the first result. The others count on from it.
    first_id: u64,
    /// How many rows there are beside those of the folders of the first file.
    row_count: usize,
}

/// A file with its results in the list.
#[derive(Debug, Clone)]
pub(crate) struct ListedFile {
    /// What was found, shared with what works out the places after edits.
    pub(crate) found: Arc<FoundFile>,
    /// The position of its first result among the results.
    pub(crate) start: usize,
    /// Where its results are in the document.
    pub(crate) current: FollowedPlaces,
    /// Where they were when the document was saved last, or when they were found if that was later. When the document is closed without saving, the results
    /// follow the edits from there, without those that are gone.
    pub(crate) saved: FollowedPlaces,
    /// How many folders it lies in.
    pub(crate) depth: usize,
    /// The folders whose rows stand right above its own, because it is the first file in them.
    pub(crate) opened_folders: Range<usize>,
    /// How many rows stand before those of its folders, without those of the folders of the first file.
    pub(crate) rows_before: usize,
}

/// A folder in which files with results lie.
#[derive(Debug, Clone)]
struct ListedFolder {
    /// The index of the first file in it.
    first_file: usize,
    /// How many folders it lies in, with itself.
    depth: usize,
    /// How many results are in it.
    count: usize,
}

/// A row as the list shows it.
#[derive(Debug, Clone)]
pub(crate) struct ResultRow<'rows> {
    /// How far it is indented.
    pub(crate) level: usize,
    /// What stands in it.
    pub(crate) content: ResultRowContent<'rows>,
}

/// What stands in a row.
#[derive(Debug, Clone)]
pub(crate) enum ResultRowContent<'rows> {
    /// A folder or a file.
    Group {
        /// Its name, or the whole path of the folder that all files share.
        name: String,
        /// How many results are in it.
        count: usize,
    },
    /// A result.
    Result {
        /// Its file.
        file: &'rows FoundFile,
        /// What was found.
        result: &'rows SearchResult,
        /// Where it is.
        position: SourcePosition,
    },
}

/// What a row is, by its position.
#[derive(Debug, Clone, Copy)]
enum RowPlace<'rows> {
    /// The folder with this index.
    Folder(usize, &'rows ListedFolder),
    /// The file with this index.
    File(usize, &'rows ListedFile),
    /// The result at this index in the file.
    Result(usize, &'rows ListedFile),
}

impl ResultRows {
    /// Creates the rows of a search whose results have ids from `first_id` on.
    pub(crate) fn new(first_id: u64) -> Self {
        Self { first_id, ..Self::default() }
    }

    /// Returns how many results there are.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Returns the id of the first result.
    pub(crate) const fn first_id(&self) -> u64 {
        self.first_id
    }

    /// Returns the file at `index`.
    pub(crate) fn file(&self, index: usize) -> Option<&ListedFile> {
        self.files.get(index)
    }

    /// Returns the file at `index`, to move its results.
    pub(crate) fn file_mut(&mut self, index: usize) -> Option<&mut ListedFile> {
        self.files.get_mut(index)
    }

    /// Returns the index of the file that holds the result at `position` among the results, or one past the last file when there is none.
    pub(crate) fn file_index(&self, position: usize) -> usize {
        self.files.partition_point(|file| file.end() <= position)
    }

    /// Returns the index of the file with the key `key`, if it has results.
    pub(crate) fn find_file(&self, key: &PathKey) -> Option<usize> {
        let index = self.files.partition_point(|file| file.found.key < *key);
        self.files.get(index).filter(|file| file.found.key == *key).map(|_| index)
    }

    /// Adds `found`, whose place is behind every file that is here, and whose results follow all edits but those from `first_edit` on.
    pub(crate) fn add(&mut self, found: FoundFile, first_edit: u64) {
        let file_index = self.files.length();
        let depth = row_depth(&found, found.key.folder_count());
        let shared_with_previous = self.files.last().map(|previous| row_depth(&found, found.key.shared_folder_count(&previous.found.key)));
        self.shared_depth = shared_with_previous.map_or(depth, |shared| self.shared_depth.min(shared));
        let first_opened = self.folders.length();
        self.open_folders.truncate(shared_with_previous.unwrap_or_default());
        for folder_depth in self.open_folders.len().saturating_add(1)..=depth {
            self.open_folders.push(self.folders.length());
            self.folders.push(ListedFolder { first_file: file_index, depth: folder_depth, count: 0 });
        }
        let result_count = found.lines.results.len();
        for folder_index in &self.open_folders {
            if let Some(folder) = self.folders.get_mut(*folder_index) {
                folder.count = folder.count.saturating_add(result_count);
            }
        }
        let places = FollowedPlaces::where_found(first_edit);
        let file = ListedFile {
            found: Arc::new(found),
            start: self.count,
            current: places.clone(),
            saved: places,
            depth,
            opened_folders: first_opened..self.folders.length(),
            rows_before: self.row_count,
        };
        self.count = file.end();
        self.row_count = self.row_count.saturating_add(file.folder_rows(file_index)).saturating_add(1).saturating_add(result_count);
        self.files.push(file);
    }

    /// Returns the row at `position`, or `None` past the last one.
    pub(crate) fn row(&self, position: usize) -> Option<ResultRow<'_>> {
        let (depth, content) = match self.place(position)? {
            RowPlace::Folder(_, folder) => {
                let path = self.files.get(folder.first_file)?.folder(folder.depth);
                // The folder that all share has its whole path, and so has a drive.
                let name = path.file_name().filter(|_| folder.depth > self.shared_depth).map(|name| name.to_string_lossy().into_owned());
                (folder.depth, ResultRowContent::Group { name: name.unwrap_or_else(|| path.display().to_string()), count: folder.count })
            }
            RowPlace::File(_, file) => {
                (file.depth.saturating_add(1), ResultRowContent::Group { name: file.found.name(), count: file.found.lines.results.len() })
            }
            RowPlace::Result(index, file) => {
                let content = ResultRowContent::Result { file: &file.found, result: file.found.lines.results.get(index)?, position: file.position_of(index)? };
                (file.depth.saturating_add(2), content)
            }
        };
        Some(ResultRow { level: depth.saturating_sub(self.first_shown_folder()).saturating_sub(1), content })
    }

    /// Returns the position among the results of the first one in or behind the row at `position`, or how many results there are when there is none.
    pub(crate) fn result_in_or_behind(&self, position: usize) -> usize {
        match self.place(position) {
            Some(RowPlace::Folder(_, folder)) => self.files.get(folder.first_file).map_or(self.count, |file| file.start),
            Some(RowPlace::File(_, file)) => file.start,
            Some(RowPlace::Result(index, file)) => file.start.saturating_add(index),
            None => self.count,
        }
    }

    /// Returns how many rows the folders of the first file have: the shared one and those below it.
    fn first_folder_rows(&self) -> usize {
        self.files.get(0).map_or(0, |file| file.depth.saturating_sub(self.first_shown_folder()))
    }

    /// Returns the index of the first folder that has a row: the shared one, or the outermost one when the files share none.
    const fn first_shown_folder(&self) -> usize {
        self.shared_depth.saturating_sub(1)
    }

    /// Returns what the row at `position` is.
    fn place(&self, position: usize) -> Option<RowPlace<'_>> {
        let Some(below) = position.checked_sub(self.first_folder_rows()) else {
            return self.folder_place(self.first_shown_folder().saturating_add(position));
        };
        let file_index = self.files.partition_point(|file| file.rows_before <= below).checked_sub(1)?;
        let file = self.files.get(file_index)?;
        let in_file = below.saturating_sub(file.rows_before);
        let folder_rows = file.folder_rows(file_index);
        if in_file < folder_rows {
            return self.folder_place(file.opened_folders.start.saturating_add(in_file));
        }
        match in_file.saturating_sub(folder_rows).checked_sub(1) {
            None => Some(RowPlace::File(file_index, file)),
            Some(index) => (index < file.found.lines.results.len()).then_some(RowPlace::Result(index, file)),
        }
    }

    /// Returns the row of the folder at `index`.
    fn folder_place(&self, index: usize) -> Option<RowPlace<'_>> {
        self.folders.get(index).map(|folder| RowPlace::Folder(index, folder))
    }

    /// Returns the position of the row of the folder at `index`.
    fn folder_row(&self, index: usize) -> Option<usize> {
        let first_file = self.folders.get(index)?.first_file;
        if first_file == 0 {
            return index.checked_sub(self.first_shown_folder());
        }
        let file = self.files.get(first_file)?;
        let above = index.checked_sub(file.opened_folders.start)?;
        Some(self.first_folder_rows().saturating_add(file.rows_before).saturating_add(above))
    }

    /// Returns the position of the row of the file at `index`.
    fn file_row(&self, index: usize) -> Option<usize> {
        let file = self.files.get(index)?;
        Some(self.first_folder_rows().saturating_add(file.rows_before).saturating_add(file.folder_rows(index)))
    }
}

impl ListRows for ResultRows {
    type Key = ResultRowKey;

    fn row_count(&self) -> usize {
        self.first_folder_rows().saturating_add(self.row_count)
    }

    fn key_at(&self, position: usize) -> Option<ResultRowKey> {
        let first_id = self.first_id;
        Some(match self.place(position)? {
            RowPlace::Folder(index, _) => ResultRowKey::Folder { first_id, index },
            RowPlace::File(index, _) => ResultRowKey::File { first_id, index },
            RowPlace::Result(index, file) => ResultRowKey::Result(first_id.saturating_add(to_number(file.start.saturating_add(index)))),
        })
    }

    fn position(&self, key: ResultRowKey) -> Option<usize> {
        match key {
            ResultRowKey::Folder { first_id, index } => self.folder_row(index).filter(|_| first_id == self.first_id),
            ResultRowKey::File { first_id, index } => self.file_row(index).filter(|_| first_id == self.first_id),
            ResultRowKey::Result(id) => {
                let position = usize::try_from(id.checked_sub(self.first_id)?).ok().filter(|position| *position < self.count)?;
                let file_index = self.file_index(position);
                let in_file = position.saturating_sub(self.files.get(file_index)?.start);
                Some(self.file_row(file_index)?.saturating_add(1).saturating_add(in_file))
            }
        }
    }
}

impl ListedFile {
    /// Returns the position behind its last result.
    pub(crate) fn end(&self) -> usize {
        self.start.saturating_add(self.found.lines.results.len())
    }

    /// Returns where its result at `index` is, but for the edits that its places do not follow yet.
    pub(crate) fn position_of(&self, index: usize) -> Option<SourcePosition> {
        let found = self.found.lines.results.get(index)?.position;
        Some(self.current.moved.as_ref().and_then(|places| places.get(index)).copied().unwrap_or(found))
    }

    /// Returns how many rows of folders stand right above its own when it is the file at `index`. Those of the first file are counted apart, because there are
    /// more of them once files come that share fewer folders.
    fn folder_rows(&self, index: usize) -> usize {
        if index == 0 { 0 } else { self.opened_folders.len() }
    }

    /// Returns the path of the folder at `depth` that the file lies in.
    fn folder(&self, depth: usize) -> PathBuf {
        let path = normalize_lexically(&self.found.path);
        // The path of the file itself comes first.
        let distance = self.depth.saturating_sub(depth).saturating_add(1);
        path.ancestors().nth(distance).unwrap_or(&path).to_path_buf()
    }
}

/// Returns how many folders the first `name_count` names of the path of `found` are: a drive and its root are one.
fn row_depth(found: &FoundFile, name_count: usize) -> usize {
    let has_drive = matches!(found.path.components().next(), Some(Component::Prefix(_)));
    name_count.saturating_sub(usize::from(has_drive))
}

#[cfg(test)]
#[path = "../tests/unit/result_rows.rs"]
mod tests;
