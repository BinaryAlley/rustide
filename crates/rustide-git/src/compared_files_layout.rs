//! The [`ComparedFilesLayout`] type: how the files of two compared commits, and those of one commit, are shown, as a tree or a list and filtered
//! (COMPARE-078, GITHISTORY-050).

use std::{collections::BTreeSet, ops::Range, path::PathBuf, sync::Arc};

use gpui::{App, Entity};
use rustide_editor_view::StepDirection;
use rustide_user_interface::TreeView;

use crate::{
    CommitFile, RepositoryPath,
    changes_filter::ChangesFilter,
    changes_model::{SectionSort, SortColumn, shown_on_one_line},
    changes_rows::list_path,
    commit_file_tree::{CommitFileTree, CommitTreeRow},
    history_window::commit_file_tree_row,
};

/// How the files of two compared commits, or of one commit, are shown.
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

impl ComparedFilesLayout {
    /// Sorts the list by the column that `name` names, or turns its order around when it is sorted by that already (GITCHANGES-081).
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, or that a tree is shown, which has none.
    pub(crate) fn sort_by(&mut self, name: &str) -> Result<(), String> {
        if !self.is_list {
            return Err("The files are shown as a tree, which has no columns.".to_owned());
        }
        let column = SortColumn::parse(name).ok_or_else(|| format!("The column is name or path, not \"{name}\"."))?;
        self.sort = self.sort.after_click_on(column);
        Ok(())
    }

    /// Collapses the folder whose row has the key `folder`, or expands it.
    pub(crate) fn toggle_folder(&mut self, folder: String) {
        if !self.collapsed.remove(&folder) {
            self.collapsed.insert(folder);
        }
    }
}

/// The files of two compared commits, or of one commit, as a layout shows them.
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
        let is_left = |file: &CommitFile| layout.filter.matches(&file.path);
        let shown_count = files.iter().filter(|file| is_left(file)).count();
        let (all, rows) = if layout.is_list {
            (CommitFileTree::list(files, layout.sort).rows, CommitFileTree::list(files.iter().filter(|file| is_left(file)), layout.sort).rows)
        } else {
            (CommitFileTree::build(files, &BTreeSet::new()).rows, CommitFileTree::build_filtered(files, &layout.collapsed, is_left).rows)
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

    /// Shows the rows in `tree`, with the one at `selected` as the selected one. The files are in the repository at `top_folder`, and the names of those are
    /// dimmed for which `is_dimmed` holds.
    pub(crate) fn show_in(
        self: &Arc<Self>,
        tree: &Entity<TreeView>,
        top_folder: PathBuf,
        selected: Option<usize>,
        is_dimmed: impl Fn(&RepositoryPath) -> bool + 'static,
        app: &mut App,
    ) {
        let shown = Arc::clone(self);
        tree.update(app, |view, tree_context| {
            let (is_list, sort, row_count) = (shown.layout.is_list, shown.layout.sort, shown.rows.len());
            let build = move |range: Range<usize>, _: &App| {
                let row_of = |row: &CommitTreeRow| {
                    let mut tree_row = commit_file_tree_row(row);
                    let Some(path) = &row.path else { return tree_row };
                    if is_list {
                        tree_row = tree_row.with_second_text(shown_on_one_line(&list_path(&top_folder, path)));
                    }
                    if is_dimmed(path) { tree_row.with_dimmed_text() } else { tree_row }
                };
                range.filter_map(|index| shown.rows.get(index)).map(row_of).collect()
            };
            view.set_columns_shown(is_list, tree_context);
            view.set_sorting(is_list.then_some((sort.column.name(), sort.is_ascending)), tree_context);
            view.set_row_source(row_count, build, selected, tree_context);
        });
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
