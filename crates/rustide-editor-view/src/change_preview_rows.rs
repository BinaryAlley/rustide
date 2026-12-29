//! The [`ChangePreviewRows`] type: the tree of the dialog Preview Changes (QUICKACT-011).

use std::{collections::BTreeSet, ops::Range};

use gpui::SharedString;
use rustide_user_interface::{RowExpansion, StatePart, TreeRow, TreeRowCheck, file_icon};
use rustide_workspace::FileKind;
use serde_json::{Value, json};

use crate::{
    change_preview::{PreviewedFile, PreviewedPlace},
    quick_action_preview::name_of,
};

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
    /// What the first row says, and its icon.
    root: (SharedString, &'static str),
    /// What is ticked, in a tree with check boxes.
    ticks: Option<Ticks>,
}

/// Which places of each file are ticked, for the files and the places in their order.
pub(crate) type TickedPlaces = Vec<Vec<bool>>;

/// What is ticked in a tree with check boxes (RENAME-038). A box above others follows from these, so that it costs nothing to draw one.
#[derive(Debug, Clone)]
struct Ticks {
    /// The places.
    places: TickedPlaces,
    /// How many places of each file are ticked.
    counts: Vec<usize>,
}

impl Ticks {
    /// Creates the ticks for `files`, all of them set.
    fn new(files: &[PreviewedFile]) -> Self {
        let places: TickedPlaces = files.iter().map(|file| vec![true; file.places().len()]).collect();
        Self { counts: places.iter().map(Vec::len).collect(), places }
    }

    /// Returns what the box of the row that stands for `kind` shows.
    fn check_of(&self, kind: RowKind) -> TreeRowCheck {
        let (ticked, all) = match kind {
            RowKind::Root => (self.counts.iter().sum(), self.places.iter().map(Vec::len).sum()),
            RowKind::File(file) => (self.counts.get(file).copied().unwrap_or_default(), self.places.get(file).map_or(0, Vec::len)),
            RowKind::Place(file, place) => (usize::from(self.places.get(file).and_then(|places| places.get(place)) == Some(&true)), 1),
        };
        match ticked {
            0 => TreeRowCheck::Unticked,
            count if count == all => TreeRowCheck::Ticked,
            _ => TreeRowCheck::Partly,
        }
    }

    /// Ticks everything that `kind` stands for, or takes its ticks away.
    fn set(&mut self, kind: RowKind, is_ticked: bool) {
        match kind {
            RowKind::Root => (0..self.places.len()).for_each(|file| self.set(RowKind::File(file), is_ticked)),
            RowKind::File(file) => {
                if let Some((places, count)) = self.places.get_mut(file).zip(self.counts.get_mut(file)) {
                    places.fill(is_ticked);
                    *count = if is_ticked { places.len() } else { 0 };
                }
            }
            RowKind::Place(file, place) => {
                let Some((places, count)) = self.places.get_mut(file).zip(self.counts.get_mut(file)) else { return };
                if let Some(tick) = places.get_mut(place).filter(|tick| **tick != is_ticked) {
                    *tick = is_ticked;
                    *count = if is_ticked { count.saturating_add(1) } else { count.saturating_sub(1) };
                }
            }
        }
    }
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
        let root = (SharedString::new_static(ROOT_LABEL), "folder-open");
        Self { files, file_rows, count, folded: BTreeSet::new(), shown: (0..count).collect(), root, ticks: None }
    }

    /// Creates the unfolded rows for `files` with a check box in each, all ticked, below one that says `label` and has the icon called `icon`.
    pub(crate) fn with_check_boxes(files: Vec<PreviewedFile>, label: impl Into<SharedString>, icon: &'static str) -> Self {
        let ticks = Some(Ticks::new(&files));
        Self { root: (label.into(), icon), ticks, ..Self::new(files) }
    }

    /// Returns which places are ticked, or `None` without check boxes.
    pub(crate) fn ticked(&self) -> Option<&TickedPlaces> {
        self.ticks.as_ref().map(|ticks| &ticks.places)
    }

    /// Ticks the row `number` with everything below it, or takes the ticks away, as `wanted` says. Without that it is ticked unless it is already, as a whole
    /// (RENAME-038). Returns whether it has a check box.
    pub(crate) fn tick(&mut self, number: usize, wanted: Option<bool>) -> bool {
        let Some((kind, ticks)) = self.kind_of(number).zip(self.ticks.as_mut()) else { return false };
        ticks.set(kind, wanted.unwrap_or_else(|| ticks.check_of(kind) != TreeRowCheck::Ticked));
        true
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
        let kind = self.kind_of(number)?;
        let with_rows = |row: TreeRow| TreeRow { expansion: self.expansion_of(number), ..row };
        let row = match kind {
            RowKind::Root => with_rows(TreeRow::new(0, self.root.0.clone(), self.root.1)),
            RowKind::File(index) => {
                let file = self.files.get(index)?;
                with_rows(TreeRow::new(1, file_text(file), file_icon(FileKind::of_path(file.path()))))
            }
            RowKind::Place(index, place) => TreeRow::new(2, self.files.get(index)?.places().get(place)?.label.clone(), "pencil"),
        };
        Some(TreeRow { check: self.ticks.as_ref().map(|ticks| ticks.check_of(kind)), ..row })
    }

    /// Returns the row `number` for automation.
    fn row_state(&self, number: usize) -> Option<Value> {
        let is_folded = self.folded.contains(&number);
        let kind = self.kind_of(number)?;
        let mut state = match kind {
            RowKind::Root => json!({ "row": number, "depth": 0, "kind": "changes", "text": self.root.0.as_ref(), "isFolded": is_folded }),
            RowKind::File(index) => {
                let file = self.files.get(index)?;
                json!({ "row": number, "depth": 1, "kind": "file", "text": file_text(file), "path": file.path().to_string_lossy(), "isFolded": is_folded })
            }
            RowKind::Place(index, place) => {
                let found = self.files.get(index)?.places().get(place)?;
                let first = found.lines.start.get().saturating_add(1);
                // Where lines only go away there is none; the first line is the one before which they were.
                let last = found.lines.end.get();
                json!({ "row": number, "depth": 2, "kind": "place", "text": found.label, "firstLine": first, "lastLine": last })
            }
        };
        if let Some((ticks, fields)) = self.ticks.as_ref().zip(state.as_object_mut()) {
            let is_ticked = match ticks.check_of(kind) {
                TreeRowCheck::Ticked => Some(true),
                TreeRowCheck::Unticked => Some(false),
                TreeRowCheck::Partly => None,
            };
            fields.insert("isTicked".to_owned(), json!(is_ticked));
            if let RowKind::File(index) = kind
                && let Some(path) = self.files.get(index)?.new_path()
            {
                fields.insert("newPath".to_owned(), json!(path.to_string_lossy()));
            }
        }
        Some(state)
    }
}

/// Returns what the row of `file` says: its name, and the one that it gets.
fn file_text(file: &PreviewedFile) -> String {
    file.new_path().map_or_else(|| file.name(), |path| format!("{} \u{2192} {}", file.name(), name_of(path)))
}

#[cfg(test)]
#[path = "../tests/unit/change_preview_rows.rs"]
mod tests;
