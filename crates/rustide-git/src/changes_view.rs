//! The [`ChangesView`] type: what the user expanded and selected in the trees of the Git Changes window, and the visible rows derived from it
//! (GITCHANGES-006, GITCHANGES-053 to GITCHANGES-055).

use std::{
    array,
    collections::BTreeSet,
    mem,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

use crate::{
    ChangeSection, RepositoryPath,
    changes_model::{ChangeNode, ChangeTrees, SectionTree, TREE_SECTIONS, VisibleNode, section_index, section_name},
    changes_selection::{SelectedPath, SelectedRows},
};

/// The row of a section that is selected (GITCHANGES-053).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SelectedRow {
    /// The repository row at the top of the section's tree.
    Repository,
    /// A folder row, by the full path of the row's last folder (GITCHANGES-046).
    Folder(RepositoryPath),
    /// A file row, by its path.
    File(RepositoryPath),
}

impl SelectedRow {
    /// Returns whether the selected row lies in the tree of `section`, as `tree` shows it now.
    fn is_in(&self, tree: &SectionTree) -> bool {
        match self {
            Self::Repository => !tree.is_empty(),
            Self::Folder(path) => tree.contains_node(path, true),
            Self::File(path) => tree.contains_node(path, false),
        }
    }

    /// Returns the path that commands without a path act on for this row (GITCHANGES-090).
    pub(crate) fn selected_path(&self) -> SelectedPath {
        match self {
            Self::Repository => SelectedPath::Repository,
            Self::Folder(path) | Self::File(path) => SelectedPath::At(path.clone()),
        }
    }

    /// Returns the path of the row's file or folder, or `None` for the repository row.
    pub(crate) fn repository_path(&self) -> Option<&RepositoryPath> {
        match self {
            Self::Repository => None,
            Self::Folder(path) | Self::File(path) => Some(path),
        }
    }

    /// Returns whether `folder` is a folder strictly above this row.
    fn is_under(&self, folder: &RepositoryPath) -> bool {
        match self {
            Self::Repository => false,
            Self::Folder(path) | Self::File(path) => path.is_inside(folder),
        }
    }
}

/// What the user expanded and selected in the trees of the Git Changes window, remembered while the solution is open (GITCHANGES-006, GITCHANGES-055).
#[derive(Debug)]
pub(crate) struct ChangesView {
    /// The folder rows that are collapsed in each section, by the path of the row's last folder, or the path of a folder inside it.
    collapsed: [BTreeSet<RepositoryPath>; 3],
    /// Whether the repository row is collapsed in each section.
    are_roots_collapsed: [bool; 3],
    /// Whether each section is expanded, remembered across reads while the solution is open (GITCHANGES-006).
    expanded_sections: [bool; 3],
    /// The selected row of each section (GITCHANGES-053).
    selected: [Option<SelectedRow>; 3],
    /// The section whose tree had the keyboard focus last (GITCHANGES-090).
    last_focused: Option<ChangeSection>,
    /// The trees that the visible rows were built from.
    cached_trees: Option<Arc<ChangeTrees>>,
    /// The top folder of the repository whose trees are shown, to tell another solution or repository apart.
    cached_top_folder: Option<PathBuf>,
    /// The rows of each section's tree that are visible, ignoring whether the section itself is expanded.
    visible: [Vec<VisibleNode>; 3],
}

impl Default for ChangesView {
    fn default() -> Self {
        Self {
            collapsed: array::from_fn(|_| BTreeSet::new()),
            are_roots_collapsed: [false; 3],
            expanded_sections: [true; 3],
            selected: array::from_fn(|_| None),
            last_focused: None,
            cached_trees: None,
            cached_top_folder: None,
            visible: array::from_fn(|_| Vec::new()),
        }
    }
}

impl ChangesView {
    /// Returns the section whose tree had the keyboard focus last.
    pub(crate) const fn last_focused(&self) -> Option<ChangeSection> {
        self.last_focused
    }

    /// Notes that the tree of `section` has the keyboard focus.
    pub(crate) fn focus_section(&mut self, section: ChangeSection) {
        self.last_focused = Some(section);
    }

    /// Returns the selected row of `section`.
    pub(crate) fn selected(&self, section: ChangeSection) -> Option<&SelectedRow> {
        self.selected.get(section_index(section)).and_then(Option::as_ref)
    }

    /// Returns the rows that the Git Changes window lists for `section`: those of its tree, while the section is expanded.
    pub(crate) fn shown_rows(&self, section: ChangeSection) -> &[VisibleNode] {
        let index = section_index(section);
        if self.expanded_sections.get(index).copied().unwrap_or_default() { self.visible.get(index).map_or(&[], Vec::as_slice) } else { &[] }
    }

    /// Returns the trees that the window shows.
    pub(crate) fn trees(&self) -> Option<&Arc<ChangeTrees>> {
        self.cached_trees.as_ref()
    }

    /// Returns the collapsed folders of `section`.
    pub(crate) fn collapsed_folders(&self, section: ChangeSection) -> Option<&BTreeSet<RepositoryPath>> {
        self.collapsed.get(section_index(section))
    }

    /// Returns whether the cached visible rows were built from `trees`.
    pub(crate) fn is_cache_for(&self, trees: &ChangeTrees) -> bool {
        self.cached_trees.as_ref().is_some_and(|known| ptr::eq(Arc::as_ptr(known), trees))
    }

    /// Returns the shown rows of `section`, computed from `trees` and the current expansion when the cache is for other trees, for a state read that
    /// arrives before the window took over the new trees.
    pub(crate) fn rows_for_read(&self, section: ChangeSection, trees: &ChangeTrees) -> Vec<VisibleNode> {
        let index = section_index(section);
        if !self.expanded_sections.get(index).copied().unwrap_or_default() {
            return Vec::new();
        }
        let root_collapsed = self.are_roots_collapsed.get(index).copied().unwrap_or_default();
        let Some(collapsed) = self.collapsed.get(index) else { return Vec::new() };
        trees.section(section).visible(root_collapsed, collapsed)
    }

    /// Returns the position of the selected row in the rows that the tree of `section` shows, if it is one of them.
    pub(crate) fn selected_row_index(&self, section: ChangeSection) -> Option<usize> {
        let rows = self.shown_rows(section);
        let selected = self.selected(section)?;
        rows.iter().position(|row| self.row_key(section, *row).as_ref() == Some(selected))
    }

    /// Returns which row of `section`'s shown rows `row` stands for.
    pub(crate) fn row_key(&self, section: ChangeSection, row: VisibleNode) -> Option<SelectedRow> {
        match row {
            VisibleNode::Repository => Some(SelectedRow::Repository),
            VisibleNode::Node(index) => {
                let node = self.cached_trees.as_ref()?.section(section).node(index)?;
                Some(row_key_of(node))
            }
        }
    }

    /// Returns the row at `index` of the shown rows of `section`.
    pub(crate) fn row_at(&self, section: ChangeSection, index: usize) -> Option<VisibleNode> {
        self.shown_rows(section).get(index).copied()
    }

    /// Returns whether the section `section` is expanded.
    pub(crate) fn is_section_expanded(&self, section: ChangeSection) -> bool {
        self.expanded_sections.get(section_index(section)).copied().unwrap_or_default()
    }

    /// Returns whether the row `node` of `section` is expanded; files are never expanded.
    pub(crate) fn is_node_expanded(&self, section: ChangeSection, node: &ChangeNode) -> bool {
        node.is_folder && !self.collapsed.get(section_index(section)).is_some_and(|collapsed| collapsed.contains(&node.path))
    }

    /// Returns whether the repository row of `section` is expanded.
    pub(crate) fn is_root_expanded(&self, section: ChangeSection) -> bool {
        !self.are_roots_collapsed.get(section_index(section)).copied().unwrap_or_default()
    }

    /// Takes over the trees that the repository now has, or `None` when there is none. Selection follows its file when others come and go, and moves
    /// to the row after it when it leaves (GITCHANGES-055). What was expanded is reset when another repository or solution is shown (GITCHANGES-055).
    pub(crate) fn follow_trees(&mut self, trees: Option<&Arc<ChangeTrees>>, top_folder: Option<&Path>) -> bool {
        let is_other_repository = self.cached_top_folder.as_deref() != top_folder;
        if is_other_repository {
            self.reset_controls();
        }
        self.cached_top_folder = top_folder.map(Path::to_path_buf);
        let Some(trees) = trees else {
            self.cached_trees = None;
            for rows in &mut self.visible {
                rows.clear();
            }
            return true;
        };
        if self.cached_trees.as_ref().is_some_and(|known| Arc::ptr_eq(known, trees)) && !is_other_repository {
            return false;
        }
        let old_trees = self.cached_trees.take();
        let old_visible = mem::take(&mut self.visible);
        let new_visible: [Vec<VisibleNode>; 3] = array::from_fn(|index| {
            let section = TREE_SECTIONS.get(index).copied().unwrap_or(ChangeSection::Changes);
            let root_collapsed = self.are_roots_collapsed.get(index).copied().unwrap_or_default();
            self.collapsed.get(index).map_or_else(Vec::new, |collapsed| trees.section(section).visible(root_collapsed, collapsed))
        });
        self.migrate_selections(old_trees.as_deref(), &old_visible, trees, &new_visible, is_other_repository);
        self.visible = new_visible;
        self.cached_trees = Some(Arc::clone(trees));
        true
    }

    /// Moves the selection of each section to the row that took its place when where it was has gone (GITCHANGES-055).
    fn migrate_selections(
        &mut self,
        old_trees: Option<&ChangeTrees>,
        old_visible: &[Vec<VisibleNode>; 3],
        new_trees: &ChangeTrees,
        new_visible: &[Vec<VisibleNode>; 3],
        is_other_repository: bool,
    ) {
        for section in TREE_SECTIONS {
            let index = section_index(section);
            let Some(selected) = self.selected.get(index).and_then(Option::as_ref) else { continue };
            let new_tree = new_trees.section(section);
            if !is_other_repository && selected.is_in(new_tree) {
                continue;
            }
            let old_tree = old_trees.map(|trees| trees.section(section));
            let next = old_tree.and_then(|old_tree| {
                let old_rows = old_visible.get(index)?;
                let new_rows = new_visible.get(index)?;
                let old_index = old_rows.iter().position(|row| row_key_in(old_tree, *row).as_ref() == Some(selected))?;
                old_rows
                    .iter()
                    .skip(old_index.saturating_add(1))
                    .chain(old_rows.get(..old_index).map_or(&[][..], |rows| rows).iter().rev())
                    .filter_map(|row| row_key_in(old_tree, *row))
                    .find(|key| new_rows.iter().any(|row| row_key_in(new_tree, *row).as_ref() == Some(key)))
            });
            let selected_slot = self.selected.get_mut(index);
            if let Some(slot) = selected_slot {
                *slot = next;
            }
        }
    }

    /// Forgets what was expanded and selected, because another repository or no repository is shown (GITCHANGES-055).
    fn reset_controls(&mut self) {
        for set in &mut self.collapsed {
            set.clear();
        }
        self.are_roots_collapsed = [false; 3];
        self.expanded_sections = [true; 3];
        self.selected = array::from_fn(|_| None);
        self.last_focused = None;
        self.cached_trees = None;
        for rows in &mut self.visible {
            rows.clear();
        }
    }

    /// Expands or collapses the section `section`, if it has a tree. Returns whether it did.
    pub(crate) fn toggle_section(&mut self, section: ChangeSection, has_tree: bool) -> bool {
        let index = section_index(section);
        if !has_tree {
            return false;
        }
        if let Some(expanded) = self.expanded_sections.get_mut(index) {
            *expanded = !*expanded;
        }
        true
    }

    /// Selects the row that the path `place` names in `section`, expanding the folders around it so that it is visible.
    pub(crate) fn select_path(&mut self, section: ChangeSection, place: Option<&RepositoryPath>) -> Result<(), String> {
        let index = section_index(section);
        let Some(trees) = self.cached_trees.as_ref() else { return Err("The repository has not been read.".to_owned()) };
        let tree = trees.section(section);
        let selected = match place {
            None if tree.is_empty() => return Err(format!("There is no repository row in {}.", section_name(section))),
            None => SelectedRow::Repository,
            Some(path) => tree
                .find_node(path, true)
                .map(|_| SelectedRow::Folder(path.clone()))
                .or_else(|| tree.node(tree.find_node(path, false)?).map(|_| SelectedRow::File(path.clone())))
                .ok_or_else(|| format!("There is no row {path:?} in {}.", section_name(section)))?,
        };
        if let Some(expanded) = self.expanded_sections.get_mut(index) {
            *expanded = true;
        }
        if let Some(path) = place {
            let is_folder_selected = matches!(selected, SelectedRow::Folder(_));
            self.expand_around(section, path, !is_folder_selected);
        } else if let Some(slot) = self.are_roots_collapsed.get_mut(index) {
            *slot = false;
        }
        if let Some(slot) = self.selected.get_mut(index) {
            *slot = Some(selected);
        }
        self.last_focused = Some(section);
        self.rebuild_visible();
        Ok(())
    }

    /// Expands the folders that hold the row with the path `path`, so that the row is visible. `include_self` expands the folder at `path` as well.
    fn expand_around(&mut self, section: ChangeSection, path: &RepositoryPath, include_self: bool) {
        let index = section_index(section);
        let Some(collapsed) = self.collapsed.get_mut(index) else { return };
        for ancestor in ancestor_paths(path, include_self) {
            let _was_removed = collapsed.remove(&ancestor);
        }
        if let Some(slot) = self.are_roots_collapsed.get_mut(index) {
            *slot = false;
        }
    }

    /// Collapses or expands the folder row that `place` names in `section`, or the repository row for `None`. Returns whether it changed anything.
    pub(crate) fn toggle_node(&mut self, section: ChangeSection, place: Option<&RepositoryPath>) -> Result<(), String> {
        let Some(trees) = self.cached_trees.as_ref() else { return Err("The repository has not been read.".to_owned()) };
        let tree = trees.section(section);
        let index = section_index(section);
        match place {
            None => {
                if tree.is_empty() {
                    return Err("There is no repository row to collapse.".to_owned());
                }
                let Some(collapsed) = self.are_roots_collapsed.get_mut(index) else { return Ok(()) };
                *collapsed = !*collapsed;
                if *collapsed && self.selected(section).is_some_and(|selected| !matches!(selected, SelectedRow::Repository)) {
                    self.select_row_key(section, SelectedRow::Repository);
                }
            }
            Some(path) => {
                if tree.find_folder(path).is_none() {
                    return Err(format!("There is no folder {path:?} to collapse."));
                }
                let Some(collapsed) = self.collapsed.get_mut(index) else { return Ok(()) };
                let becomes_collapsed = if collapsed.contains(path) {
                    let _was_removed = collapsed.remove(path);
                    false
                } else {
                    collapsed.insert(path.clone());
                    true
                };
                if becomes_collapsed && self.selected(section).is_some_and(|selected| selected.is_under(path)) {
                    self.select_row_key(section, SelectedRow::Folder(path.clone()));
                }
            }
        }
        self.rebuild_visible();
        Ok(())
    }

    /// Collapses every folder of `section`, leaving only the outermost rows. A selection inside a folder moves to that outermost folder (GITCHANGES-084).
    pub(crate) fn collapse_all(&mut self, section: ChangeSection) -> Result<(), String> {
        self.change_all_folders(section, true)
    }

    /// Expands every folder of `section` (GITCHANGES-084).
    pub(crate) fn expand_all(&mut self, section: ChangeSection) -> Result<(), String> {
        self.change_all_folders(section, false)
    }

    /// Collapses or expands every folder of `section`.
    fn change_all_folders(&mut self, section: ChangeSection, is_collapsed: bool) -> Result<(), String> {
        let Some(trees) = self.cached_trees.as_ref() else { return Err("The repository has not been read.".to_owned()) };
        let tree = trees.section(section);
        if tree.is_empty() {
            return Err(format!("The section {} has no changes.", section_name(section)));
        }
        let index = section_index(section);
        let selected = self.selected(section).cloned();
        let new_selection = if is_collapsed {
            let folder_paths: Vec<RepositoryPath> = tree.folder_paths().cloned().collect();
            if let Some(collapsed) = self.collapsed.get_mut(index) {
                collapsed.extend(folder_paths);
            }
            self.collapsed
                .get(index)
                .and_then(|collapsed| selected.as_ref().and_then(|selected| outermost_collapsed_ancestor(tree, selected, collapsed)).map(SelectedRow::Folder))
        } else {
            if let Some(collapsed) = self.collapsed.get_mut(index) {
                collapsed.clear();
            }
            if let Some(slot) = self.are_roots_collapsed.get_mut(index) {
                *slot = false;
            }
            None
        };
        if let Some(row) = new_selection {
            self.select_row_key(section, row);
        }
        self.rebuild_visible();
        Ok(())
    }

    /// Sets the selected row of `section`.
    fn select_row_key(&mut self, section: ChangeSection, row: SelectedRow) {
        if let Some(slot) = self.selected.get_mut(section_index(section)) {
            *slot = Some(row);
        }
    }

    /// Rebuilds the visible rows from the trees that are shown and what is collapsed.
    fn rebuild_visible(&mut self) {
        let Some(trees) = self.cached_trees.as_ref() else { return };
        for section in TREE_SECTIONS {
            let index = section_index(section);
            let root_collapsed = self.are_roots_collapsed.get(index).copied().unwrap_or_default();
            let Some(collapsed) = self.collapsed.get(index) else { continue };
            let rows = trees.section(section).visible(root_collapsed, collapsed);
            if let Some(slot) = self.visible.get_mut(index) {
                *slot = rows;
            }
        }
    }

    /// Returns the selected rows of Changes and Staged Changes, for the commands that act on the selected row (GITCHANGES-090).
    pub(crate) fn selected_rows(&self) -> SelectedRows {
        SelectedRows {
            changes: self.selected(ChangeSection::Changes).map(SelectedRow::selected_path),
            staged: self.selected(ChangeSection::Staged).map(SelectedRow::selected_path),
        }
    }
}

/// Returns which row the visible row `row` of `tree` stands for.
fn row_key_in(tree: &SectionTree, row: VisibleNode) -> Option<SelectedRow> {
    match row {
        VisibleNode::Repository => (!tree.is_empty()).then_some(SelectedRow::Repository),
        VisibleNode::Node(index) => tree.node(index).map(row_key_of),
    }
}

/// Returns which row `node` stands for.
fn row_key_of(node: &ChangeNode) -> SelectedRow {
    if node.is_folder { SelectedRow::Folder(node.path.clone()) } else { SelectedRow::File(node.path.clone()) }
}

/// Returns the paths of the folders above `path`, from the outermost on, and `path` itself when `include_self` is true.
pub(crate) fn ancestor_paths(path: &RepositoryPath, include_self: bool) -> Vec<RepositoryPath> {
    let bytes = path.as_bytes();
    let mut ancestors = Vec::new();
    for (position, byte) in bytes.iter().enumerate() {
        if *byte == b'/' {
            ancestors.push(RepositoryPath::from_bytes(bytes.get(..position).unwrap_or_default().to_vec()));
        }
    }
    if include_self {
        ancestors.push(path.clone());
    }
    ancestors
}

/// Returns the outermost collapsed folder above the selected row, if there is one (GITCHANGES-055, GITCHANGES-084).
fn outermost_collapsed_ancestor(tree: &SectionTree, selected: &SelectedRow, collapsed: &BTreeSet<RepositoryPath>) -> Option<RepositoryPath> {
    let path = selected.repository_path()?;
    ancestor_paths(path, false).into_iter().find(|ancestor| tree.find_folder(ancestor).is_some() && collapsed.contains(ancestor))
}
