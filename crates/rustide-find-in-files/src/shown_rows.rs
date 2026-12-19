//! The [`ShownRows`] type.

use std::ops::Range;

use crate::{block_list::BlockList, grouping::Grouping, result_filters::ShownResults};

/// The rows of the results that fit the filters, grouped in one way (FINDFILES-033, FINDFILES-072).
///
/// They name the files and folders by their indexes among all of the search, shown or not, so that a row keeps its name whatever else is hidden. A clone shares
/// the rows. Adding a file costs the same however many there are, and so does finding a row, but for a search that grows with the logarithm of their number.
#[derive(Debug, Clone, Default)]
pub(crate) struct ShownRows {
    /// Which groups have rows.
    grouping: Grouping,
    /// How many files of the search were looked at. Those behind them are not shown yet.
    seen_count: usize,
    /// How many folders all files of the search share, also the hidden ones, so that folders keep their rows.
    shared_depth: usize,
    /// The files that have shown results, in their order.
    files: BlockList<ShownFile>,
    /// The folders that they lie in, in the order of their rows. Those of the first file are all here, also the ones above the shared folder, which have no
    /// row.
    folders: BlockList<ShownFolder>,
    /// The positions in `folders` of those that the last file lies in, the outermost first.
    open_folders: Vec<usize>,
    /// How many results are shown.
    count: usize,
    /// How many rows there are beside those of the folders of the first file.
    row_count: usize,
}

/// A file with shown results.
#[derive(Debug, Clone)]
pub(crate) struct ShownFile {
    /// Its index among the files of the search.
    pub(crate) index: usize,
    /// How many of its results are shown.
    pub(crate) count: usize,
    /// How many results are shown before its first one.
    pub(crate) start: usize,
    /// How many folders it lies in.
    pub(crate) depth: usize,
    /// Which of its results are shown.
    results: ShownResults,
    /// The positions of the folders whose rows stand right above its own, because it is the first file in them.
    opened_folders: Range<usize>,
    /// How many rows stand before those of its folders, without those of the folders of the first file.
    rows_before: usize,
}

/// A folder in which files with shown results lie.
#[derive(Debug, Clone)]
pub(crate) struct ShownFolder {
    /// Its index among the folders of the search.
    pub(crate) index: usize,
    /// How many results in it are shown.
    pub(crate) count: usize,
    /// How many folders it lies in, with itself.
    pub(crate) depth: usize,
    /// How many results are shown before the first one in it.
    pub(crate) start: usize,
    /// The position of the first file in it among the shown ones.
    first_file: usize,
}

/// What a row is, by its position.
#[derive(Debug, Clone, Copy)]
pub(crate) enum RowPlace<'rows> {
    /// A folder.
    Folder(&'rows ShownFolder),
    /// A file.
    File(&'rows ShownFile),
    /// The result at this position among the shown ones of the file.
    Result(&'rows ShownFile, usize),
}

impl ShownRows {
    /// Creates the rows of a search of which no file was looked at yet, in the groups of `grouping`.
    pub(crate) fn new(grouping: Grouping) -> Self {
        Self { grouping, ..Self::default() }
    }

    /// Returns which groups have rows.
    pub(crate) const fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// Returns how many files of the search were looked at.
    pub(crate) const fn seen_count(&self) -> usize {
        self.seen_count
    }

    /// Returns how many results are shown.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Takes note that the first `seen_count` files of the search were looked at, which share `shared_depth` folders.
    pub(crate) const fn set_seen(&mut self, seen_count: usize, shared_depth: usize) {
        self.seen_count = seen_count;
        self.shared_depth = shared_depth;
    }

    /// Adds the file at `index` among those of the search behind those that are here. `results` says which of its results are shown, which are `count`, and
    /// `folders` are the indexes of the folders that it lies in, the outermost first.
    pub(crate) fn add(&mut self, index: usize, (results, count): (ShownResults, usize), folders: &[usize]) {
        let is_open = |(position, folder): &(&usize, &usize)| self.folders.get(**position).is_some_and(|open| open.index == **folder);
        let shared = self.open_folders.iter().zip(folders).take_while(is_open).count();
        let (file_position, first_opened) = (self.files.length(), self.folders.length());
        self.open_folders.truncate(shared);
        for (above, folder) in folders.iter().enumerate().skip(shared) {
            self.open_folders.push(self.folders.length());
            self.folders.push(ShownFolder { index: *folder, count: 0, depth: above.saturating_add(1), start: self.count, first_file: file_position });
        }
        for position in &self.open_folders {
            if let Some(folder) = self.folders.get_mut(*position) {
                folder.count = folder.count.saturating_add(count);
            }
        }
        let file = ShownFile {
            index,
            count,
            start: self.count,
            depth: folders.len(),
            results,
            opened_folders: first_opened..self.folders.length(),
            rows_before: self.row_count,
        };
        self.count = self.count.saturating_add(count);
        self.row_count = self.row_count.saturating_add(self.group_rows(&file)).saturating_add(count);
        self.files.push(file);
    }

    /// Returns how many rows there are.
    pub(crate) fn row_count(&self) -> usize {
        self.first_folder_rows().saturating_add(self.row_count)
    }

    /// Returns what the row at `position` is, or `None` past the last one.
    pub(crate) fn place(&self, position: usize) -> Option<RowPlace<'_>> {
        let Some(below) = position.checked_sub(self.first_folder_rows()) else {
            return self.folders.get(self.first_shown_folder().saturating_add(position)).map(RowPlace::Folder);
        };
        let file = self.files.get(self.files.partition_point(|file| file.rows_before <= below).checked_sub(1)?)?;
        let in_file = below.saturating_sub(file.rows_before);
        if in_file < self.folder_rows(file) {
            return self.folders.get(file.opened_folders.start.saturating_add(in_file)).map(RowPlace::Folder);
        }
        match in_file.checked_sub(self.group_rows(file)) {
            None => Some(RowPlace::File(file)),
            Some(index) => (index < file.count).then_some(RowPlace::Result(file, index)),
        }
    }

    /// Returns how far a row is indented that stands below the folder of `file`, `levels` further in than the folder's own.
    pub(crate) fn level_in(&self, file: &ShownFile, levels: usize) -> usize {
        if self.grouping.has_folders() { self.level_of(file.depth).saturating_add(levels) } else { 0 }
    }

    /// Returns how far the row of a folder in `depth` folders is indented.
    pub(crate) const fn level_of(&self, depth: usize) -> usize {
        depth.saturating_sub(self.first_shown_folder()).saturating_sub(1)
    }

    /// Returns whether the folder in `depth` folders is the outermost one that has a row, or lies above it.
    pub(crate) const fn is_outermost(&self, depth: usize) -> bool {
        depth <= self.shared_depth
    }

    /// Returns the position of the row of the folder at `index` among those of the search, if it has one.
    pub(crate) fn folder_row(&self, index: usize) -> Option<usize> {
        let position = self.folders.partition_point(|folder| folder.index < index);
        let folder = self.folders.get(position).filter(|folder| folder.index == index && self.grouping.has_folders())?;
        if folder.first_file == 0 {
            return position.checked_sub(self.first_shown_folder());
        }
        let file = self.files.get(folder.first_file)?;
        let above = position.checked_sub(file.opened_folders.start)?;
        Some(self.first_folder_rows().saturating_add(file.rows_before).saturating_add(above))
    }

    /// Returns the position of the row of the file at `index` among those of the search, if it has one.
    pub(crate) fn file_row(&self, index: usize) -> Option<usize> {
        let file = self.find_file(index).filter(|_| self.grouping.has_files())?;
        Some(self.first_row_of(file).saturating_add(self.folder_rows(file)))
    }

    /// Returns the position of the row of the result at `result_index` in the file at `index` among those of the search, if it is shown.
    pub(crate) fn result_row(&self, index: usize, result_index: usize) -> Option<usize> {
        let file = self.find_file(index)?;
        let in_file = file.position_of(result_index)?;
        Some(self.first_row_of(file).saturating_add(self.group_rows(file)).saturating_add(in_file))
    }

    /// Returns the file that has the result at `position` among the shown ones.
    pub(crate) fn file_with(&self, position: usize) -> Option<&ShownFile> {
        self.files.get(self.files.partition_point(|file| file.start <= position).checked_sub(1)?).filter(|file| position < file.end())
    }

    /// Returns the file at `index` among those of the search, if any of its results is shown.
    fn find_file(&self, index: usize) -> Option<&ShownFile> {
        self.files.get(self.files.partition_point(|file| file.index < index)).filter(|file| file.index == index)
    }

    /// Returns the position of the first row that stands there because of `file`.
    fn first_row_of(&self, file: &ShownFile) -> usize {
        self.first_folder_rows().saturating_add(file.rows_before)
    }

    /// Returns how many rows the folders of the first file have: the shared one and those below it.
    fn first_folder_rows(&self) -> usize {
        self.files.get(0).filter(|_| self.grouping.has_folders()).map_or(0, |file| file.depth.saturating_sub(self.first_shown_folder()))
    }

    /// Returns the position of the first folder that has a row: the shared one, or the outermost one when the files share none.
    const fn first_shown_folder(&self) -> usize {
        self.shared_depth.saturating_sub(1)
    }

    /// Returns how many rows of folders stand right above those of `file`. Those of the first file are counted apart, because there are more of them once
    /// files come that share fewer folders.
    fn folder_rows(&self, file: &ShownFile) -> usize {
        if file.rows_before == 0 || !self.grouping.has_folders() { 0 } else { file.opened_folders.len() }
    }

    /// Returns how many rows of groups stand right above the results of `file`: its own and those of its folders.
    fn group_rows(&self, file: &ShownFile) -> usize {
        self.folder_rows(file).saturating_add(usize::from(self.grouping.has_files()))
    }
}

impl ShownFile {
    /// Returns how many results are shown up to its last one.
    pub(crate) const fn end(&self) -> usize {
        self.start.saturating_add(self.count)
    }

    /// Returns the index among all results of the file of the one at `position` among the shown ones.
    pub(crate) fn result_index(&self, position: usize) -> Option<usize> {
        match &self.results {
            ShownResults::All => (position < self.count).then_some(position),
            ShownResults::Only(indexes) => indexes.get(position).copied(),
        }
    }

    /// Returns the position among the shown results of the file of the one at `index` among all, if it is shown.
    fn position_of(&self, index: usize) -> Option<usize> {
        match &self.results {
            ShownResults::All => (index < self.count).then_some(index),
            ShownResults::Only(indexes) => indexes.binary_search(&index).ok(),
        }
    }
}
