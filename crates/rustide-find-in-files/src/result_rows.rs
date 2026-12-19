//! The [`ResultRows`] type.

use std::{
    iter, mem,
    ops::Range,
    path::{Component, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::normalize_lexically;
use rustide_user_interface::ListRows;
use rustide_workspace::SourcePosition;

use crate::{
    block_list::BlockList,
    grouping::Grouping,
    path_key::PathKey,
    result_filters::{ResultFilters, ShownResults},
    result_list::{FollowedPlaces, to_number},
    result_row_key::ResultRowKey,
    search_result::SearchResult,
    searched_file::FoundFile,
    shown_rows::{RowPlace, ShownFile, ShownRows},
};

/// The most results that are looked at on the user interface thread for a text, before they are shown.
const MOST_SEARCHED_AT_ONCE: usize = 1_000;

/// The most files that are looked at there for anything else.
const MOST_FILES_AT_ONCE: usize = 5_000;

/// The results of a search at one moment, and the rows that show those of them that fit the filters (FINDFILES-033, FINDFILES-072): the folder that all files
/// share, the folders below it and the files, each with the results in it under it.
///
/// A clone shares the results. Adding a file costs the same however many there are, and so does finding a row, but for a search that grows with the logarithm
/// of their number.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResultRows {
    /// The files that have results, in their order. Those of a search whose results were added to others come behind these, in an order of their own.
    files: BlockList<ListedFile>,
    /// The index of the first file of each search but the first one.
    parts: Vec<usize>,
    /// The folders that they lie in, also those above the shared one, each before what is in it.
    folders: BlockList<ListedFolder>,
    /// The indexes of the folders that the last file lies in, the outermost first.
    open_folders: Vec<usize>,
    /// How many folders all files share.
    shared_depth: usize,
    /// How many results there are.
    count: usize,
    /// The id of the first result. The others count on from it.
    first_id: u64,
    /// The rows that are shown.
    shown: ShownRows,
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
    /// The index of the innermost folder that it lies in.
    folder: Option<usize>,
}

/// A folder in which files with results lie.
#[derive(Debug, Clone)]
struct ListedFolder {
    /// The index of the first file in it.
    first_file: usize,
    /// How many folders it lies in, with itself.
    depth: usize,
    /// The index of the folder that it lies in itself.
    parent: Option<usize>,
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

impl ResultRows {
    /// Creates the rows of a search whose results have ids from `first_id` on.
    pub(crate) fn new(first_id: u64) -> Self {
        Self { first_id, ..Self::default() }
    }

    /// Returns how many results there are.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Returns how many results are shown.
    pub(crate) const fn shown_count(&self) -> usize {
        self.shown.count()
    }

    /// Returns the keys of the shown results, in their order.
    pub(crate) fn shown_keys(&self) -> impl Iterator<Item = ResultRowKey> {
        (0..self.row_count()).filter_map(|row| self.key_at(row)).filter(|key| matches!(key, ResultRowKey::Result(_)))
    }

    /// Returns whether `key` is that of a result that is shown.
    pub(crate) fn is_shown_result(&self, key: ResultRowKey) -> bool {
        matches!(key, ResultRowKey::Result(_)) && self.position(key).is_some()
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

    /// Returns the indexes of the file with the key `key`, which it has once for each search that found something in it.
    pub(crate) fn find_files(&self, key: &PathKey) -> Vec<usize> {
        let starts = [0].into_iter().chain(self.parts.iter().copied());
        let ends = self.parts.iter().copied().chain([self.files.length()]);
        let found_in = |(start, end): (usize, usize)| {
            let index = self.files.partition_point_in(start..end, |file| file.found.key < *key);
            self.files.get(index).filter(|file| index < end && file.found.key == *key).map(|_| index)
        };
        starts.zip(ends).filter_map(found_in).collect()
    }

    /// Makes the rows ready for the files of one more search, whose order begins anew.
    pub(crate) fn begin_part(&mut self) {
        self.parts.push(self.files.length());
    }

    /// Adds `found`, whose place is behind every file of its search that is here, and whose results follow all edits but those from `first_edit` on. It has no
    /// row before [`Self::show_rest`].
    pub(crate) fn add(&mut self, found: FoundFile, first_edit: u64) {
        let file_index = self.files.length();
        let depth = row_depth(&found, found.key.folder_count());
        let shared_with_previous = self.files.last().map(|previous| row_depth(&found, found.key.shared_folder_count(&previous.found.key)));
        self.shared_depth = shared_with_previous.map_or(depth, |shared| self.shared_depth.min(shared));
        self.open_folders.truncate(shared_with_previous.unwrap_or_default());
        for folder_depth in self.open_folders.len().saturating_add(1)..=depth {
            let parent = self.open_folders.last().copied();
            self.open_folders.push(self.folders.length());
            self.folders.push(ListedFolder { first_file: file_index, depth: folder_depth, parent });
        }
        let places = FollowedPlaces::where_found(first_edit);
        let folder = self.open_folders.last().copied();
        let file = ListedFile { found: Arc::new(found), start: self.count, current: places.clone(), saved: places, folder };
        self.count = file.end();
        self.files.push(file);
    }

    /// Returns the groups that the rows stand in.
    pub(crate) const fn grouping(&self) -> Grouping {
        self.shown.grouping()
    }

    /// Returns the same results in the groups of `grouping`, of which none is shown before [`Self::show_rest`].
    pub(crate) fn with_nothing_shown(&self, grouping: Grouping) -> Self {
        Self { shown: ShownRows::new(grouping), ..self.clone() }
    }

    /// Returns whether files were added that were not looked at yet.
    pub(crate) const fn has_rest(&self) -> bool {
        self.shown.seen_count() < self.files.length()
    }

    /// Returns whether [`Self::show_rest`] with `filters` takes so little time that the user interface can wait for it.
    pub(crate) fn is_rest_small(&self, filters: &ResultFilters) -> bool {
        let seen_count = self.shown.seen_count();
        let first_result = self.files.get(seen_count).map_or(self.count, |file| file.start);
        let is_soon_searched = !filters.has_text() || self.count.saturating_sub(first_result) <= MOST_SEARCHED_AT_ONCE;
        is_soon_searched && self.files.length().saturating_sub(seen_count) <= MOST_FILES_AT_ONCE
    }

    /// Shows those results that fit `filters` of the files that were not looked at yet, behind the others. When `is_stopped` is set meanwhile it ends early,
    /// and the rows are of no use.
    pub(crate) fn show_rest(&mut self, filters: &ResultFilters, is_stopped: &AtomicBool) {
        for index in self.shown.seen_count()..self.files.length() {
            if is_stopped.load(Ordering::Relaxed) {
                return;
            }
            let Some(file) = self.files.get(index) else { break };
            let Some(results) = filters.shown_in(&file.found, is_stopped) else { continue };
            let count = match &results {
                ShownResults::All => file.found.lines.results.len(),
                ShownResults::Only(indexes) => indexes.len(),
            };
            let folders = if self.shown.grouping().has_folders() { self.folders_of(file) } else { Vec::new() };
            self.shown.add(index, (results, count), &folders);
        }
        self.shown.set_seen(self.files.length(), self.shared_depth);
    }

    /// Shows what `other` shows, which has the same results or a first part of them. Returns what was shown before.
    pub(crate) fn show_as(&mut self, other: Self) -> ShownRows {
        mem::replace(&mut self.shown, other.shown)
    }

    /// Returns the indexes of the folders that `file` lies in, the outermost first.
    fn folders_of(&self, file: &ListedFile) -> Vec<usize> {
        let mut folders: Vec<usize> = iter::successors(file.folder, |index| self.folders.get(*index)?.parent).collect();
        folders.reverse();
        folders
    }

    /// Returns the row at `position`, or `None` past the last one.
    pub(crate) fn row(&self, position: usize) -> Option<ResultRow<'_>> {
        let (level, content) = match self.shown.place(position)? {
            RowPlace::Folder(shown) => {
                let folder = self.folders.get(shown.index)?;
                let path = self.folder_path(folder)?;
                // The folder that all share has its whole path, and so has a drive.
                let name = path.file_name().filter(|_| !self.shown.is_outermost(shown.depth)).map(|name| name.to_string_lossy().into_owned());
                let name = name.unwrap_or_else(|| path.display().to_string());
                (self.shown.level_of(shown.depth), ResultRowContent::Group { name, count: shown.count })
            }
            RowPlace::File(shown) => {
                let name = self.files.get(shown.index)?.found.name();
                (self.shown.level_in(shown, 1), ResultRowContent::Group { name, count: shown.count })
            }
            RowPlace::Result(shown, index_in_shown) => {
                let (file, index) = (self.files.get(shown.index)?, shown.result_index(index_in_shown)?);
                let content = ResultRowContent::Result { file: &file.found, result: file.found.lines.results.get(index)?, position: file.position_of(index)? };
                let levels = if self.shown.grouping().has_files() { 2 } else { 1 };
                (self.shown.level_in(shown, levels), content)
            }
        };
        Some(ResultRow { level, content })
    }

    /// Returns the position among the shown results of the first one in or behind the row at `row`, or how many are shown when there is none.
    pub(crate) fn result_in_or_behind(&self, row: usize) -> usize {
        match self.shown.place(row) {
            Some(RowPlace::Folder(folder)) => folder.start,
            Some(RowPlace::File(file)) => file.start,
            Some(RowPlace::Result(file, index)) => file.start.saturating_add(index),
            None => self.shown.count(),
        }
    }

    /// Returns the position among all results of the one at `position` among the shown ones.
    pub(crate) fn position_of_shown(&self, position: usize) -> Option<usize> {
        let shown = self.shown.file_with(position)?;
        let index = shown.result_index(position.checked_sub(shown.start)?)?;
        Some(self.files.get(shown.index)?.start.saturating_add(index))
    }

    /// Returns the positions among the shown results of those in the file of the one at `position`.
    pub(crate) fn shown_in_same_file(&self, position: usize) -> Range<usize> {
        self.shown.file_with(position).map_or(position..position, |file| file.start..file.end())
    }

    /// Returns the path of `folder`.
    fn folder_path(&self, folder: &ListedFolder) -> Option<PathBuf> {
        let file = self.files.get(folder.first_file)?;
        let path = normalize_lexically(&file.found.path);
        // The path of the file itself comes first.
        let distance = self.folders.get(file.folder?)?.depth.saturating_sub(folder.depth).saturating_add(1);
        Some(path.ancestors().nth(distance).unwrap_or(&path).to_path_buf())
    }

    /// Returns the id of the result at `index_in_shown` among the shown ones of `shown`.
    fn id_of(&self, shown: &ShownFile, index_in_shown: usize) -> Option<u64> {
        let position = self.files.get(shown.index)?.start.saturating_add(shown.result_index(index_in_shown)?);
        Some(self.first_id.saturating_add(to_number(position)))
    }
}

impl ListRows for ResultRows {
    type Key = ResultRowKey;

    fn row_count(&self) -> usize {
        self.shown.row_count()
    }

    fn key_at(&self, position: usize) -> Option<ResultRowKey> {
        let first_id = self.first_id;
        Some(match self.shown.place(position)? {
            RowPlace::Folder(folder) => ResultRowKey::Folder { first_id, index: folder.index },
            RowPlace::File(file) => ResultRowKey::File { first_id, index: file.index },
            RowPlace::Result(file, index) => ResultRowKey::Result(self.id_of(file, index)?),
        })
    }

    fn position(&self, key: ResultRowKey) -> Option<usize> {
        match key {
            ResultRowKey::Folder { first_id, index } => self.shown.folder_row(index).filter(|_| first_id == self.first_id),
            ResultRowKey::File { first_id, index } => self.shown.file_row(index).filter(|_| first_id == self.first_id),
            ResultRowKey::Result(id) => {
                let position = usize::try_from(id.checked_sub(self.first_id)?).ok().filter(|position| *position < self.count)?;
                let file_index = self.file_index(position);
                self.shown.result_row(file_index, position.checked_sub(self.files.get(file_index)?.start)?)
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
}

/// Returns how many folders the first `name_count` names of the path of `found` are: a drive and its root are one.
fn row_depth(found: &FoundFile, name_count: usize) -> usize {
    let has_drive = matches!(found.path.components().next(), Some(Component::Prefix(_)));
    name_count.saturating_sub(usize::from(has_drive))
}

#[cfg(test)]
#[path = "../tests/unit/result_rows.rs"]
mod tests;
