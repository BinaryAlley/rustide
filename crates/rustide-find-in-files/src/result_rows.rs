//! The [`ResultRows`] type.

use std::{
    collections::HashSet,
    iter, mem,
    ops::Range,
    path::{Component, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::normalize_lexically;
use rustide_user_interface::{ColumnSorting, ListRows, SortValue};
use rustide_workspace::SourcePosition;

use crate::{
    arranged_rows::{ArrangedRow, ArrangedRows},
    block_list::BlockList,
    group_tree::{GroupId, GroupTree, GroupValue, ResultPlace},
    grouping::{GroupLevel, Grouping},
    path_key::PathKey,
    result_columns::{CODE, LINE, file_column},
    result_filters::{ResultFilters, ShownResults},
    result_list::{FollowedPlaces, to_number},
    result_row_key::ResultRowKey,
    row_order::RowOrder,
    search_result::{SearchResult, width_of},
    searched_file::FoundFile,
    shown_rows::{RowPlace, ShownFile, ShownRows},
};

/// The most results that are looked at one by one on the user interface thread before they are shown, for a text or to put them into an order.
const MOST_SEARCHED_AT_ONCE: usize = 1_000;

/// The most files that are looked at there for anything else.
pub(crate) const MOST_FILES_AT_ONCE: usize = 5_000;

/// The results of a search at one moment, and the rows that show those of them that fit the filters (FINDFILES-033, FINDFILES-072): the folder that all files
/// share, the folders below it and the files, each with the results in it under it, or other groups (FINDFILES-088).
///
/// A clone shares the results. Adding a file costs the same however many there are, and so does finding a row, but for a search that grows with the logarithm
/// of their number. Only rows that do not stand in the order of the search are all made anew when results come ([`RowOrder::is_of_the_search`]).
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
    /// The extensions of the files in small letters, which are few even for very many files.
    extensions: Arc<HashSet<String>>,
    /// How many folders all files share.
    shared_depth: usize,
    /// How many results there are.
    count: usize,
    /// The id of the first result. The others count on from it.
    first_id: u64,
    /// The line that repeats the search, once there is one.
    description: Option<Arc<str>>,
    /// The rows that are shown.
    shown: ShownResultRows,
}

/// The rows that show results.
#[derive(Debug, Clone, Default)]
pub(crate) struct ShownResultRows {
    /// How they are put together.
    order: RowOrder,
    /// The results that fit the filters, in the order of the search.
    files: ShownRows,
    /// Their rows when these stand in another order.
    arranged: Option<Arc<ArrangedRows>>,
    /// The result whose line is the widest, while they are text.
    widest: Option<WidestLine>,
}

/// A wide line of text.
#[derive(Debug, Clone, Copy)]
struct WidestLine {
    /// About how wide it is, in letters.
    width: usize,
    /// The index of its file.
    file: usize,
    /// The index of the result in the file.
    index: usize,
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
    /// The line that repeats the search.
    Search(&'rows str),
    /// A folder, a file or an extension.
    Group {
        /// Its name, or the whole path of a folder that does not stand below the one that it is in.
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
        self.shown.files.count()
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

    /// Returns how many files have results, each counted once for each search that found something in it.
    pub(crate) const fn file_count(&self) -> usize {
        self.files.length()
    }

    /// Returns these files with what was found in them, shown or not, in their order.
    pub(crate) fn found_files(&self) -> impl Iterator<Item = &FoundFile> {
        (0..self.files.length()).filter_map(|index| self.files.get(index)).map(|file| &*file.found)
    }

    /// Returns those of these files that lie in another folder than the one before them: at least one for each folder that has files itself.
    pub(crate) fn first_files_of_folders(&self) -> impl Iterator<Item = &FoundFile> {
        let mut previous = None;
        let files = (0..self.files.length()).filter_map(|index| self.files.get(index));
        files.filter(move |file| previous.replace(file.folder) != Some(file.folder)).map(|file| &*file.found)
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

    /// Returns whether any of the files lies in the folder with the key `folder` itself, and not only below it. It does not look into each file, because there
    /// can be very many.
    pub(crate) fn has_files_in(&self, folder: &PathKey) -> bool {
        let starts = [0].into_iter().chain(self.parts.iter().copied());
        let ends = self.parts.iter().copied().chain([self.files.length()]);
        let is_found_in = |(start, end): (usize, usize)| {
            let first = self.files.partition_point_in(start..end, |file| file.found.key < *folder);
            let file = self.files.get(first).filter(|_| first < end)?;
            // The files below a folder stand together, so the folder is the one that lies so many levels above the first of them.
            let levels = file.found.key.folders_below(folder)?.len();
            let index = (0..levels).try_fold(file.folder, |inner, _| Some(self.folders.get(inner?)?.parent))?;
            let mut files = (first..end).filter_map(|position| self.files.get(position));
            files.any(|other| other.folder == index && other.found.key.folder() == *folder).then_some(())
        };
        starts.zip(ends).any(|part| is_found_in(part).is_some())
    }

    /// Returns whether any of the files has the extension `small_letters`, which is in small letters.
    pub(crate) fn has_extension(&self, small_letters: &str) -> bool {
        self.extensions.contains(small_letters)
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
        let extension = found.extension().to_lowercase();
        if !self.extensions.contains(&extension) {
            Arc::make_mut(&mut self.extensions).insert(extension);
        }
        let places = FollowedPlaces::where_found(first_edit);
        let folder = self.open_folders.last().copied();
        let file = ListedFile { found: Arc::new(found), start: self.count, current: places.clone(), saved: places, folder };
        self.count = file.end();
        self.files.push(file);
    }

    /// Makes `description` the line that repeats the search.
    pub(crate) fn describe(&mut self, description: &str) {
        self.description = Some(description.into());
    }

    /// Returns how the rows are put together.
    pub(crate) const fn order(&self) -> RowOrder {
        self.shown.order
    }

    /// Returns the same results in the order `order`, of which none is shown before [`Self::show_rest`].
    pub(crate) fn with_nothing_shown(&self, order: RowOrder) -> Self {
        let grouping = if order.is_of_the_search() { order.grouping } else { Grouping::NONE };
        Self { shown: ShownResultRows { order, files: ShownRows::new(grouping), arranged: None, widest: None }, ..self.clone() }
    }

    /// Returns whether files were added that were not looked at yet.
    pub(crate) const fn has_rest(&self) -> bool {
        self.shown.files.seen_count() < self.files.length()
    }

    /// Returns whether [`Self::show_rest`] with `filters` takes so little time that the user interface can wait for it.
    pub(crate) fn is_rest_small(&self, filters: &ResultFilters) -> bool {
        let is_arranged = !self.shown.order.is_of_the_search();
        // Rows in another order are all made anew.
        let first_file = if is_arranged { 0 } else { self.shown.files.seen_count() };
        let first_result = self.files.get(first_file).map_or(self.count, |file| file.start);
        let looks_at_each = is_arranged || self.shown.order.is_text || filters.has_text();
        let is_soon_seen = !looks_at_each || self.count.saturating_sub(first_result) <= MOST_SEARCHED_AT_ONCE;
        is_soon_seen && self.files.length().saturating_sub(first_file) <= MOST_FILES_AT_ONCE
    }

    /// Shows those results that fit `filters` of the files that were not looked at yet, behind the others or in their places. When `is_stopped` is set
    /// meanwhile it ends early, and the rows are of no use.
    pub(crate) fn show_rest(&mut self, filters: &ResultFilters, is_stopped: &AtomicBool) {
        let has_folders = self.shown.order.is_of_the_search() && self.shown.order.grouping.has_folders();
        for index in self.shown.files.seen_count()..self.files.length() {
            if is_stopped.load(Ordering::Relaxed) {
                return;
            }
            let Some(file) = self.files.get(index) else { break };
            let Some(results) = filters.shown_in(&file.found, is_stopped) else { continue };
            let count = match &results {
                ShownResults::All => file.found.lines.results.len(),
                ShownResults::Only(indexes) => indexes.len(),
            };
            if self.shown.order.is_text {
                let widest = WidestLine::of(index, &file.found, &results);
                self.shown.widest = self.shown.widest.into_iter().chain(widest).max_by_key(|line| line.width);
            }
            let folders = if has_folders { self.folders_of(file) } else { Vec::new() };
            self.shown.files.add(index, (results, count), &folders);
        }
        self.shown.files.set_seen(self.files.length(), self.shared_depth);
        if !self.shown.order.is_of_the_search() {
            self.shown.arranged = self.arrange(is_stopped).map(Arc::new);
        }
    }

    /// Returns the rows of the shown results in their groups, or `None` when `is_stopped` was set meanwhile.
    fn arrange(&self, is_stopped: &AtomicBool) -> Option<ArrangedRows> {
        let mut tree = GroupTree::default();
        for index in 0..self.files.length() {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let file = self.files.get(index)?;
            let group = self.enter_groups(&mut tree, index, file);
            if let Some(shown) = self.shown.files.find_file(index) {
                let in_file = (0..shown.count).filter_map(|position| shown.result_index(position));
                tree.add(group, in_file.map(|result| ResultPlace { file: index, index: result, position: file.start.saturating_add(result) }));
            }
        }
        if let Some(sorting) = self.shown.order.sorting {
            self.sort(&mut tree, sorting);
        }
        Some(ArrangedRows::new(tree, self.count))
    }

    /// Sorts the results in each group of `tree` as `sorting` says: those of Line and Col by number, and the others by their text (FINDFILES-090).
    fn sort(&self, tree: &mut GroupTree, ColumnSorting { column, direction }: ColumnSorting) {
        let of_result = |place: &ResultPlace| self.files.get(place.file)?.found.lines.results.get(place.index);
        if column == CODE {
            tree.sort_results(|results| direction.sort_by_key(results, |place| SortValue::Text(of_result(place).map_or("", |result| &result.text))));
        } else if let Some(text_of) = file_column(column) {
            let texts: Vec<String> = self.found_files().map(text_of).collect();
            tree.sort_results(|results| direction.sort_by_key(results, |place| SortValue::Text(texts.get(place.file).map_or("", String::as_str))));
        } else {
            let numbers_of = |file: &ListedFile| -> Vec<u64> {
                let number =
                    |index| file.position_of(index).map_or(0, |place| u64::from(if column == LINE { place.line } else { place.column.unwrap_or_default() }));
                (0..file.found.lines.results.len()).map(number).collect()
            };
            let numbers: Vec<u64> = (0..self.files.length()).filter_map(|index| self.files.get(index)).flat_map(numbers_of).collect();
            tree.sort_results(|results| direction.sort_by_key(results, |place| SortValue::Number(numbers.get(place.position).copied().unwrap_or_default())));
        }
    }

    /// Returns the innermost group of `tree` that the results of `file` are in, which has the index `index`. Those that are not there yet are added.
    fn enter_groups(&self, tree: &mut GroupTree, index: usize, file: &ListedFile) -> usize {
        let has_folder_tree = self.shown.order.grouping.levels().next() == Some(GroupLevel::Path);
        let mut group = GroupTree::ROOT;
        for level in self.shown.order.grouping.levels() {
            let value = match level {
                GroupLevel::Path if has_folder_tree => {
                    for folder in self.folders_of(file).into_iter().skip(self.shown.files.first_shown_folder()) {
                        group = tree.enter(group, GroupValue::Folder(folder), index);
                    }
                    continue;
                }
                GroupLevel::Path => GroupValue::WholeFolder(file.found.key.folder()),
                // Below the folders a file has its row for each search, as without other levels.
                GroupLevel::File if has_folder_tree => GroupValue::File(index),
                GroupLevel::File => GroupValue::WholeFile(file.found.key.clone()),
                GroupLevel::Extension => GroupValue::Extension(file.found.extension().to_lowercase()),
            };
            group = tree.enter(group, value, index);
        }
        group
    }

    /// Shows what `other` shows, which has the same results or a first part of them. Returns what was shown before.
    pub(crate) fn show_as(&mut self, other: Self) -> ShownResultRows {
        mem::replace(&mut self.shown, other.shown)
    }

    /// Returns how many rows stand above those of the results and their groups: the one that repeats the search.
    fn rows_above(&self) -> usize {
        usize::from(self.shown.order.is_text && self.description.is_some())
    }

    /// Returns the indexes of the folders that `file` lies in, the outermost first.
    fn folders_of(&self, file: &ListedFile) -> Vec<usize> {
        let mut folders: Vec<usize> = iter::successors(file.folder, |index| self.folders.get(*index)?.parent).collect();
        folders.reverse();
        folders
    }

    /// Returns the row at `position`, or `None` past the last one.
    pub(crate) fn row(&self, position: usize) -> Option<ResultRow<'_>> {
        let Some(below) = position.checked_sub(self.rows_above()) else {
            return Some(ResultRow { level: 0, content: ResultRowContent::Search(self.description.as_deref()?) });
        };
        if let Some(arranged) = &self.shown.arranged {
            return match arranged.at(below)? {
                ArrangedRow::Group(group) => Some(ResultRow { level: group.level, content: self.group_content(group.id, group.count)? }),
                ArrangedRow::Result(result, level) => Some(ResultRow { level, content: self.result_content(result.file, result.index)? }),
            };
        }
        let shown = &self.shown.files;
        Some(match shown.place(below)? {
            RowPlace::Folder(folder) => {
                ResultRow { level: shown.level_of(folder.depth), content: self.group_content(GroupId::Folder(folder.index), folder.count)? }
            }
            RowPlace::File(file) => ResultRow { level: shown.level_in(file, 1), content: self.group_content(GroupId::File(file.index), file.count)? },
            RowPlace::Result(file, index) => {
                let levels = if self.shown.order.grouping.has_files() { 2 } else { 1 };
                ResultRow { level: shown.level_in(file, levels), content: self.result_content(file.index, file.result_index(index)?)? }
            }
        })
    }

    /// Returns what stands in the row of the group `id`, in which `count` results are shown.
    fn group_content(&self, id: GroupId, count: usize) -> Option<ResultRowContent<'_>> {
        let name = match id {
            GroupId::Folder(index) => {
                let folder = self.folders.get(index)?;
                let path = self.folder_path(folder)?;
                // The folder that all share has its whole path, and so has a drive.
                let name = path.file_name().filter(|_| !self.shown.files.is_outermost(folder.depth)).map(|name| name.to_string_lossy().into_owned());
                name.unwrap_or_else(|| path.display().to_string())
            }
            GroupId::File(index) => self.files.get(index)?.found.name(),
            GroupId::WholeFolder(index) => self.files.get(index)?.found.folder(),
            GroupId::Extension(index) => self.files.get(index)?.found.extension(),
        };
        Some(ResultRowContent::Group { name, count })
    }

    /// Returns what stands in the row of the result at `index` in the file at `file_index`.
    fn result_content(&self, file_index: usize, index: usize) -> Option<ResultRowContent<'_>> {
        let file = self.files.get(file_index)?;
        Some(ResultRowContent::Result { file: &file.found, result: file.found.lines.results.get(index)?, position: file.position_of(index)? })
    }

    /// Returns the position among the shown results of the first one in or behind the row at `row`, or how many are shown when there is none.
    pub(crate) fn result_in_or_behind(&self, row: usize) -> usize {
        let below = row.saturating_sub(self.rows_above());
        if let Some(arranged) = &self.shown.arranged {
            return arranged.result_in_or_behind(below);
        }
        match self.shown.files.place(below) {
            Some(RowPlace::Folder(folder)) => folder.start,
            Some(RowPlace::File(file)) => file.start,
            Some(RowPlace::Result(file, index)) => file.start.saturating_add(index),
            None => self.shown.files.count(),
        }
    }

    /// Returns the position among all results of the one at `position` among the shown ones.
    pub(crate) fn position_of_shown(&self, position: usize) -> Option<usize> {
        if let Some(arranged) = &self.shown.arranged {
            return arranged.result_at(position).map(|result| result.position);
        }
        let shown = self.shown.files.file_with(position)?;
        let index = shown.result_index(position.checked_sub(shown.start)?)?;
        Some(self.files.get(shown.index)?.start.saturating_add(index))
    }

    /// Returns the positions among the shown results of those in the file of the one at `position`, as far as they stand together.
    pub(crate) fn shown_in_same_file(&self, position: usize) -> Range<usize> {
        match &self.shown.arranged {
            Some(arranged) => arranged.same_file_around(position),
            None => self.shown.files.file_with(position).map_or(position..position, |file| file.start..file.end()),
        }
    }

    /// Returns the key of the row of the group `id`.
    fn key_of(&self, id: GroupId) -> ResultRowKey {
        let (first_id, grouping) = (self.first_id, self.shown.order.grouping);
        match id {
            GroupId::Folder(index) => ResultRowKey::Folder { first_id, index },
            GroupId::File(index) => ResultRowKey::File { first_id, index },
            GroupId::WholeFolder(index) => ResultRowKey::Group { first_id, index, level: GroupLevel::Path, grouping },
            GroupId::Extension(index) => ResultRowKey::Group { first_id, index, level: GroupLevel::Extension, grouping },
        }
    }

    /// Returns the position of the row of the group `id` below those above all, if it has one.
    fn group_row(&self, id: GroupId) -> Option<usize> {
        match (&self.shown.arranged, id) {
            (Some(arranged), _) => arranged.group_row(id),
            (None, GroupId::Folder(index)) => self.shown.files.folder_row(index),
            (None, GroupId::File(index)) => self.shown.files.file_row(index),
            (None, GroupId::WholeFolder(_) | GroupId::Extension(_)) => None,
        }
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
        let below = self.shown.arranged.as_ref().map_or_else(|| self.shown.files.row_count(), |arranged| arranged.row_count());
        below.saturating_add(self.rows_above())
    }

    fn key_at(&self, position: usize) -> Option<ResultRowKey> {
        let Some(below) = position.checked_sub(self.rows_above()) else { return Some(ResultRowKey::Search) };
        if let Some(arranged) = &self.shown.arranged {
            return Some(match arranged.at(below)? {
                ArrangedRow::Group(group) => self.key_of(group.id),
                ArrangedRow::Result(result, _) => ResultRowKey::Result(self.first_id.saturating_add(to_number(result.position))),
            });
        }
        Some(match self.shown.files.place(below)? {
            RowPlace::Folder(folder) => self.key_of(GroupId::Folder(folder.index)),
            RowPlace::File(file) => self.key_of(GroupId::File(file.index)),
            RowPlace::Result(file, index) => ResultRowKey::Result(self.id_of(file, index)?),
        })
    }

    fn position(&self, key: ResultRowKey) -> Option<usize> {
        let below = match key {
            ResultRowKey::Search => return (self.rows_above() > 0).then_some(0),
            ResultRowKey::Folder { first_id, index } => self.group_row(GroupId::Folder(index)).filter(|_| first_id == self.first_id),
            ResultRowKey::File { first_id, index } => self.group_row(GroupId::File(index)).filter(|_| first_id == self.first_id),
            ResultRowKey::Group { first_id, index, level, grouping } => {
                let id = match level {
                    GroupLevel::Path => GroupId::WholeFolder(index),
                    GroupLevel::File => GroupId::File(index),
                    GroupLevel::Extension => GroupId::Extension(index),
                };
                self.group_row(id).filter(|_| first_id == self.first_id && grouping == self.shown.order.grouping)
            }
            ResultRowKey::Result(id) => {
                let position = usize::try_from(id.checked_sub(self.first_id)?).ok().filter(|position| *position < self.count)?;
                if let Some(arranged) = &self.shown.arranged {
                    arranged.result_row(position)
                } else {
                    let file_index = self.file_index(position);
                    self.shown.files.result_row(file_index, position.checked_sub(self.files.get(file_index)?.start)?)
                }
            }
        };
        Some(below?.saturating_add(self.rows_above()))
    }

    fn can_be_selected(&self, key: ResultRowKey) -> bool {
        key != ResultRowKey::Search
    }

    fn widest_row(&self) -> Option<usize> {
        let result =
            self.shown.widest.and_then(|line| Some((line.width, self.shown.files.result_row(line.file, line.index)?.saturating_add(self.rows_above()))));
        let search = self.description.as_deref().filter(|_| self.rows_above() > 0).map(|text| (width_of(text), 0));
        result.into_iter().chain(search).max_by_key(|(width, _)| *width).map(|(_, row)| row)
    }
}

impl WidestLine {
    /// Returns the widest line of the `results` that are shown of `found`, which is the file at `file`.
    fn of(file: usize, found: &FoundFile, results: &ShownResults) -> Option<Self> {
        let all = &found.lines.results;
        let index = match results {
            ShownResults::All => (0..all.len()).max_by_key(|index| all.get(*index).map(|result| result.width))?,
            ShownResults::Only(indexes) => indexes.iter().copied().max_by_key(|index| all.get(*index).map(|result| result.width))?,
        };
        let width = all.get(index)?.width.saturating_add(width_of(&found.path.to_string_lossy()));
        Some(Self { width, file, index })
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
