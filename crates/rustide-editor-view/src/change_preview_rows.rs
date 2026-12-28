//! The [`ChangePreviewRows`] type: the tree of the dialog Preview Changes (QUICKACT-011).

use std::{collections::BTreeSet, ops::Range};

use rustide_user_interface::{RowExpansion, StatePart, TreeRow, file_icon};
use rustide_workspace::FileKind;
use serde_json::{Value, json};

use crate::change_preview::{PreviewedFile, PreviewedPlace};

/// What the first row says.
const ROOT_LABEL: &str = "Changes";

/// The rows for the files that change and for the places in them. Each has a number, which counts all rows from the top as if none was folded, and so stays.
#[derive(Debug, Clone)]
pub(crate) struct ChangePreviewRows {
    /// The files, in the order in which they show.
    files: Vec<PreviewedFile>,
    /// The number of the row of each file.
    file_rows: Vec<usize>,
    /// How many rows there are, those that are folded away included.
    count: usize,
    /// The rows that are folded.
    folded: BTreeSet<usize>,
    /// The numbers of the rows that show, in order.
    shown: Vec<usize>,
}

/// What a row stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKind {
    /// All files.
    Root,
    /// The file with this index.
    File(usize),
    /// A place, by the index of its file and its own in there.
    Place(usize, usize),
}

impl ChangePreviewRows {
    /// Creates the unfolded rows for `files`.
    pub(crate) fn new(files: Vec<PreviewedFile>) -> Self {
        let mut count = 1_usize;
        let mut file_rows = Vec::with_capacity(files.len());
        for file in &files {
            file_rows.push(count);
            count = count.saturating_add(1).saturating_add(file.places().len());
        }
        Self { files, file_rows, count, folded: BTreeSet::new(), shown: (0..count).collect() }
    }

    /// Returns the files.
    pub(crate) fn files(&self) -> &[PreviewedFile] {
        &self.files
    }

    /// Returns how many rows show.
    pub(crate) const fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// Returns the number of the row that shows at `index`.
    pub(crate) fn number_at(&self, index: usize) -> Option<usize> {
        self.shown.get(index).copied()
    }

    /// Returns where the row `number` shows, or `None` while it is folded away.
    pub(crate) fn index_of(&self, number: usize) -> Option<usize> {
        self.shown.binary_search(&number).ok()
    }

    /// Returns the index of the file that the row `number` leads to and the place in there: its own, or the first one of a file or of all files.
    pub(crate) fn target_of(&self, number: usize) -> Option<(usize, &PreviewedPlace)> {
        let (file, place) = match self.kind_of(number)? {
            RowKind::Root => (0, 0),
            RowKind::File(file) => (file, 0),
            RowKind::Place(file, place) => (file, place),
        };
        Some((file, self.files.get(file)?.places().get(place)?))
    }

    /// Folds or unfolds the row `number`, and returns whether that can be done with it.
    pub(crate) fn toggle(&mut self, number: usize) -> bool {
        if !matches!(self.kind_of(number), Some(RowKind::Root | RowKind::File(_))) {
            return false;
        }
        if !self.folded.remove(&number) {
            self.folded.insert(number);
        }
        self.arrange();
        true
    }

    /// Unfolds what hides the row `number`.
    pub(crate) fn reveal(&mut self, number: usize) {
        let above = match self.kind_of(number) {
            Some(RowKind::Place(file, _)) => self.file_rows.get(file).copied(),
            Some(RowKind::Root | RowKind::File(_)) | None => None,
        };
        let is_root_unfolded = number > 0 && self.folded.remove(&0);
        let is_file_unfolded = above.is_some_and(|row| self.folded.remove(&row));
        if is_root_unfolded || is_file_unfolded {
            self.arrange();
        }
    }

    /// Returns the rows of the tree at the positions `range`.
    pub(crate) fn tree_rows(&self, range: Range<usize>) -> Vec<TreeRow> {
        self.shown.get(range).unwrap_or_default().iter().filter_map(|number| self.tree_row(*number)).collect()
    }

    /// Returns the rows that show for automation, those of `part`.
    pub(crate) fn state(&self, part: StatePart) -> Vec<Value> {
        part.read_items(self.shown.iter().skip(part.start()).filter_map(|number| self.row_state(*number)))
    }

    /// Returns what the row `number` stands for, or `None` when there is no such row.
    fn kind_of(&self, number: usize) -> Option<RowKind> {
        if number >= self.count {
            return None;
        }
        let Some(file) = self.file_rows.partition_point(|row| *row <= number).checked_sub(1) else { return Some(RowKind::Root) };
        let below = number.saturating_sub(*self.file_rows.get(file)?);
        Some(below.checked_sub(1).map_or(RowKind::File(file), |place| RowKind::Place(file, place)))
    }

    /// Finds out which rows show.
    fn arrange(&mut self) {
        self.shown = vec![0];
        if self.folded.contains(&0) {
            return;
        }
        for (file, row) in self.files.iter().zip(&self.file_rows) {
            let place_count = if self.folded.contains(row) { 0 } else { file.places().len() };
            self.shown.extend((0..=place_count).map(|below| row.saturating_add(below)));
        }
    }

    /// Returns whether the row `number`, which has rows below it, shows them.
    fn expansion_of(&self, number: usize) -> RowExpansion {
        if self.folded.contains(&number) { RowExpansion::Collapsed } else { RowExpansion::Expanded }
    }

    /// Returns the row `number` as the tree shows it.
    fn tree_row(&self, number: usize) -> Option<TreeRow> {
        let with_rows = |row: TreeRow| TreeRow { expansion: self.expansion_of(number), ..row };
        Some(match self.kind_of(number)? {
            RowKind::Root => with_rows(TreeRow::new(0, ROOT_LABEL, "folder-open")),
            RowKind::File(index) => {
                let file = self.files.get(index)?;
                with_rows(TreeRow::new(1, file.name(), file_icon(FileKind::of_path(file.path()))))
            }
            RowKind::Place(index, place) => TreeRow::new(2, self.files.get(index)?.places().get(place)?.label.clone(), "pencil"),
        })
    }

    /// Returns the row `number` for automation.
    fn row_state(&self, number: usize) -> Option<Value> {
        let is_folded = self.folded.contains(&number);
        Some(match self.kind_of(number)? {
            RowKind::Root => json!({ "row": number, "depth": 0, "kind": "changes", "text": ROOT_LABEL, "isFolded": is_folded }),
            RowKind::File(index) => {
                let file = self.files.get(index)?;
                json!({ "row": number, "depth": 1, "kind": "file", "text": file.name(), "path": file.path().to_string_lossy(), "isFolded": is_folded })
            }
            RowKind::Place(index, place) => {
                let found = self.files.get(index)?.places().get(place)?;
                let first = found.lines.start.get().saturating_add(1);
                // Where lines only go away there is none; the first line is the one before which they were.
                let last = found.lines.end.get();
                json!({ "row": number, "depth": 2, "kind": "place", "text": found.label, "firstLine": first, "lastLine": last })
            }
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/change_preview_rows.rs"]
mod tests;
