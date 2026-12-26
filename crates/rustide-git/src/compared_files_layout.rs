//! The [`ComparedFilesLayout`] type: how the files of two compared commits are shown, as a tree or a list and filtered (COMPARE-078).

use std::collections::BTreeSet;

use rustide_editor_view::StepDirection;

use crate::{
    CommitFile, RepositoryPath,
    changes_filter::ChangesFilter,
    changes_model::SectionSort,
    commit_file_tree::{CommitFileTree, CommitTreeRow},
};

/// How the files of two compared commits are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ComparedFilesLayout {
    /// Whether they are shown as a list with columns instead of a tree.
    pub(crate) is_list: bool,
    /// Which of them are shown.
    pub(crate) filter: ChangesFilter,
    /// How the list is sorted.
    pub(crate) sort: SectionSort,
    /// The folders of the tree that are collapsed, by their paths.
    pub(crate) collapsed: BTreeSet<String>,
}

/// The files of two compared commits as a layout shows them.
#[derive(Debug, Default)]
pub(crate) struct ArrangedFiles {
    /// The layout.
    pub(crate) layout: ComparedFilesLayout,
    /// The rows that are shown, top to bottom.
    pub(crate) rows: Vec<CommitTreeRow>,
    /// The number of files that the filter leaves, those in collapsed folders among them.
    pub(crate) shown_count: usize,
    /// All files in the order of the tree or the list, with the row of each one that is shown.
    order: Vec<(RepositoryPath, Option<usize>)>,
}

impl ArrangedFiles {
    /// Arranges `files` as `layout` says. For thousands of files this takes a while, so it belongs on a background thread.
    pub(crate) fn new(files: &[CommitFile], layout: ComparedFilesLayout) -> Self {
        let left: Vec<&CommitFile> = files.iter().filter(|file| layout.filter.matches(&file.path)).collect();
        let shown_count = left.len();
        let (all, rows) = if layout.is_list {
            (CommitFileTree::list(files, layout.sort).rows, CommitFileTree::list(left, layout.sort).rows)
        } else {
            (CommitFileTree::build(files, &BTreeSet::new()).rows, CommitFileTree::build(left, &layout.collapsed).rows)
        };
        // What is shown stands in the same order as everything, so one walk finds the row of each file.
        let mut shown = rows.iter().enumerate().filter_map(|(index, row)| Some((row.path.as_ref()?, index))).peekable();
        let with_row = |path: RepositoryPath| {
            let row = shown.next_if(|(known, _)| **known == path).map(|(_, index)| index);
            (path, row)
        };
        let order = all.into_iter().filter_map(|row| row.path).map(with_row).collect();
        Self { layout, rows, shown_count, order }
    }

    /// Returns the row of the file at `path`, unless it is not shown.
    pub(crate) fn row_of(&self, path: &RepositoryPath) -> Option<usize> {
        self.order.iter().find(|(known, _)| known == path).and_then(|(_, row)| *row)
    }

    /// Returns the nearest file in `direction` from the one at `path` that is shown and for which `is_open` holds. A file that is not shown itself counts with
    /// the place that it would have (COMPARE-041, COMPARE-078).
    pub(crate) fn nearest(&self, path: &RepositoryPath, direction: StepDirection, is_open: impl Fn(&RepositoryPath) -> bool) -> Option<&RepositoryPath> {
        let place = self.order.iter().position(|(known, _)| known == path)?;
        let is_wanted = |(known, row): &&(RepositoryPath, Option<usize>)| row.is_some() && is_open(known);
        let found = match direction {
            StepDirection::Next => self.order.iter().skip(place.saturating_add(1)).find(is_wanted),
            StepDirection::Previous => self.order.get(..place)?.iter().rev().find(is_wanted),
        };
        found.map(|(known, _)| known)
    }
}

#[cfg(test)]
#[path = "../tests/unit/compared_files_layout.rs"]
mod tests;
