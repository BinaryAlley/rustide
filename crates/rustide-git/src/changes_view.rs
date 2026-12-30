//! The [`ChangesView`] type: what the user expanded and selected in the trees of the Git Changes window, and the visible rows derived from it
//! (GITCHANGES-006, GITCHANGES-053 to GITCHANGES-055).

use std::{
    array,
    collections::{BTreeSet, HashSet},
    mem,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

use crate::{
    ChangeSection, RepositoryPath,
    changes_model::{ChangeNode, ChangeTrees, ChangesLayout, SectionSort, SectionTree, TREE_SECTIONS, VisibleNode, section_index, section_name},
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
            Self::Repository => !tree.is_empty() && !tree.is_flat,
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
    collapsed: [Arc<BTreeSet<RepositoryPath>>; 3],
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
    /// The layout that the cached trees were built with, to tell whether they still match the layout that is asked for.
    cached_layout: Option<ChangesLayout>,
    /// The rows of each section's tree that are visible, ignoring whether the section itself is expanded.
    visible: [Arc<[VisibleNode]>; 3],
    /// How the sections show their files: tree or list, the filter, and how the list is sorted (GITCHANGES-080 to GITCHANGES-082).
    layout: ChangesLayout,
    /// Whether the filter box is shown (GITCHANGES-082).
    is_filter_shown: bool,
    /// The section whose filter box has the keyboard focus last.
    filter_focused: Option<ChangeSection>,
    /// The section whose "..." menu was opened last, whose filter box gets the focus when the filter is shown from it (GITCHANGES-082).
    menu_section: Option<ChangeSection>,
    /// The section whose filter box takes the focus as soon as its box is drawn.
    pending_filter_focus: Option<ChangeSection>,
    /// Whether the Stashes section is expanded, which it is not at first (GITSTASH-001).
    is_stashes_expanded: bool,
}

impl Default for ChangesView {
    fn default() -> Self {
        Self {
            collapsed: array::from_fn(|_| Arc::new(BTreeSet::new())),
            are_roots_collapsed: [false; 3],
            expanded_sections: [true; 3],
            selected: array::from_fn(|_| None),
            last_focused: None,
            cached_trees: None,
            cached_top_folder: None,
            cached_layout: None,
            visible: array::from_fn(|_| Arc::from(Vec::new())),
            layout: ChangesLayout::default(),
            is_filter_shown: false,
            filter_focused: None,
            menu_section: None,
            pending_filter_focus: None,
            is_stashes_expanded: false,
        }
    }
}

/// What the user expanded, collapsed and selected in the trees, for a repository that is shown again later (SOLSTATE-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangesArrangement {
    /// The folder rows that are collapsed in each section, by [`TREE_SECTIONS`].
    pub(crate) collapsed: [Arc<BTreeSet<RepositoryPath>>; 3],
    /// Whether the repository row is collapsed in each section.
    pub(crate) are_roots_collapsed: [bool; 3],
    /// Whether each section is expanded.
    pub(crate) expanded_sections: [bool; 3],
    /// The selected row of each section.
    pub(crate) selected: [Option<SelectedRow>; 3],
    /// Whether the Stashes section is expanded.
    pub(crate) is_stashes_expanded: bool,
}

impl Default for ChangesArrangement {
    fn default() -> Self {
        ChangesView::default().arrangement()
    }
}

/// The result of taking over the trees that the service now has.
#[derive(Debug)]
pub(crate) struct FollowedTrees {
    /// The trees and visible rows that were shown before, when new ones replaced them, to be dropped off the user interface thread.
    pub(crate) replaced: Option<ReplacedTrees>,
}

/// The trees and visible rows that the window no longer shows, by [`crate::changes_model::TREE_SECTIONS`].
pub(crate) type ReplacedTrees = (Option<Arc<ChangeTrees>>, [Arc<[VisibleNode]>; 3]);

impl ChangesView {
    /// Returns how the sections show their files now.
    pub(crate) const fn layout(&self) -> &ChangesLayout {
        &self.layout
    }

    /// Returns whether the sections show a list of files with columns instead of trees (GITCHANGES-081).
    pub(crate) const fn is_list(&self) -> bool {
        self.layout.is_list
    }

    /// Shows the files as a list or as trees from now on.
    pub(crate) fn set_is_list(&mut self, is_list: bool) {
        self.layout.is_list = is_list;
    }

    /// Returns the text of the filter box (GITCHANGES-082).
    pub(crate) fn filter_text(&self) -> &str {
        &self.layout.filter
    }

    /// Returns whether something is filtered.
    pub(crate) fn is_filtering(&self) -> bool {
        !self.layout.filter.is_empty()
    }

    /// Replaces the text of the filter box.
    pub(crate) fn set_filter_text(&mut self, text: String) {
        self.layout.filter = text;
    }

    /// Returns whether the filter box is shown.
    pub(crate) const fn is_filter_shown(&self) -> bool {
        self.is_filter_shown
    }

    /// Shows or hides the filter box.
    pub(crate) fn set_filter_shown(&mut self, is_shown: bool) {
        self.is_filter_shown = is_shown;
    }

    /// Returns how `section` is sorted in the list view.
    pub(crate) fn sort_of(&self, section: ChangeSection) -> SectionSort {
        self.layout.sorts.get(section_index(section)).copied().unwrap_or_default()
    }

    /// Sorts `section` as `sort` says in the list view.
    pub(crate) fn set_sort(&mut self, section: ChangeSection, sort: SectionSort) {
        if let Some(slot) = self.layout.sorts.get_mut(section_index(section)) {
            *slot = sort;
        }
    }

    /// Returns who the filter box that has the focus belongs to.
    pub(crate) const fn filter_focused(&self) -> Option<ChangeSection> {
        self.filter_focused
    }

    /// Notes which section's filter box has the keyboard focus.
    pub(crate) fn set_filter_focused(&mut self, section: Option<ChangeSection>) {
        self.filter_focused = section;
    }

    /// Notes which section's "..." menu was opened.
    pub(crate) fn set_menu_section(&mut self, section: Option<ChangeSection>) {
        self.menu_section = section;
    }

    /// Takes the section whose "..." menu was opened last, so that it is used once.
    pub(crate) fn take_menu_section(&mut self) -> Option<ChangeSection> {
        self.menu_section.take()
    }

    /// Asks for the filter box of `section` to take the focus as soon as it is drawn.
    pub(crate) fn want_filter_focus(&mut self, section: ChangeSection) {
        self.pending_filter_focus = Some(section);
    }

    /// Takes the section whose filter box is to take the focus when it is drawn.
    pub(crate) fn take_filter_focus(&mut self) -> Option<ChangeSection> {
        self.pending_filter_focus.take()
    }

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
        if self.expanded_sections.get(index).copied().unwrap_or_default() { self.visible.get(index).map_or(&[], |rows| rows.as_ref()) } else { &[] }
    }

    /// Returns the rows that the tree of `section` shows, shared, for a row source that outlives a single read; `None` while the
    /// section is collapsed.
    pub(crate) fn shown_rows_shared(&self, section: ChangeSection) -> Option<Arc<[VisibleNode]>> {
        let index = section_index(section);
        let is_expanded = self.expanded_sections.get(index).copied().unwrap_or_default();
        is_expanded.then(|| self.visible.get(index).map(Arc::clone)).flatten()
    }

    /// Returns the trees that the window shows.
    pub(crate) fn trees(&self) -> Option<&Arc<ChangeTrees>> {
        self.cached_trees.as_ref()
    }

    /// Returns the collapsed folders of `section`, shared, for a row source that outlives a single read.
    pub(crate) fn collapsed_folders_shared(&self, section: ChangeSection) -> Option<Arc<BTreeSet<RepositoryPath>>> {
        self.collapsed.get(section_index(section)).map(Arc::clone)
    }

    /// Returns whether the cached visible rows were built from `trees`.
    pub(crate) fn is_cache_for(&self, trees: &ChangeTrees) -> bool {
        self.cached_trees.as_ref().is_some_and(|known| ptr::eq(Arc::as_ptr(known), trees))
    }

    /// Returns whether the cached trees were built with the layout that is asked for now.
    pub(crate) fn is_layout_current(&self) -> bool {
        self.cached_trees.is_some() && self.cached_layout.as_ref() == Some(&self.layout)
    }

    /// Returns whether the trees or the top folder that is shown belong to the repository with `top_folder`.
    pub(crate) fn is_for_repository(&self, top_folder: Option<&Path>) -> bool {
        self.cached_top_folder.as_deref() == top_folder
    }

    /// Forgets what was expanded, selected, filtered and sorted, because another repository or no repository is shown (GITCHANGES-055, GITCHANGES-081,
    /// GITCHANGES-082).
    pub(crate) fn reset_for_repository(&mut self, top_folder: Option<&Path>) {
        self.reset_controls();
        self.cached_top_folder = top_folder.map(Path::to_path_buf);
    }

    /// Returns what the user expanded, collapsed and selected.
    pub(crate) fn arrangement(&self) -> ChangesArrangement {
        ChangesArrangement {
            collapsed: self.collapsed.clone(),
            are_roots_collapsed: self.are_roots_collapsed,
            expanded_sections: self.expanded_sections,
            selected: self.selected.clone(),
            is_stashes_expanded: self.is_stashes_expanded,
        }
    }

    /// Expands, collapses and selects as `arrangement` says. The rows show it once this follows the trees of the repository, and then what they do not have is
    /// not selected any more.
    pub(crate) fn arrange(&mut self, arrangement: ChangesArrangement) {
        let ChangesArrangement { collapsed, are_roots_collapsed, expanded_sections, selected, is_stashes_expanded } = arrangement;
        self.collapsed = collapsed;
        self.are_roots_collapsed = are_roots_collapsed;
        self.expanded_sections = expanded_sections;
        self.selected = selected;
        self.is_stashes_expanded = is_stashes_expanded;
        self.cached_trees = None;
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
        let tree = self.cached_trees.as_ref()?.section(section);
        rows.iter().position(|row| row_matches_selected(tree, *row, selected))
    }

    /// Returns the row at `index` of the shown rows of `section`.
    pub(crate) fn row_at(&self, section: ChangeSection, index: usize) -> Option<VisibleNode> {
        self.shown_rows(section).get(index).copied()
    }

    /// Returns whether the Stashes section is expanded (GITSTASH-001).
    pub(crate) const fn is_stashes_expanded(&self) -> bool {
        self.is_stashes_expanded
    }

    /// Expands or collapses the Stashes section, and returns whether it is expanded now (GITSTASH-001).
    pub(crate) fn toggle_stashes(&mut self) -> bool {
        self.is_stashes_expanded = !self.is_stashes_expanded;
        self.is_stashes_expanded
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
    pub(crate) fn follow_trees(&mut self, trees: Option<&Arc<ChangeTrees>>, top_folder: Option<&Path>) -> FollowedTrees {
        let is_other_repository = self.cached_top_folder.as_deref() != top_folder;
        let old_trees = self.cached_trees.take();
        let empty_visible = || array::from_fn(|_| Arc::from(Vec::new()));
        let old_visible = mem::replace(&mut self.visible, empty_visible());
        if is_other_repository {
            self.reset_controls();
        }
        self.cached_top_folder = top_folder.map(Path::to_path_buf);
        let Some(trees) = trees else {
            self.cached_layout = None;
            let replaced = replaced_trees(old_trees, old_visible);
            return FollowedTrees { replaced };
        };
        if !is_other_repository && old_trees.as_ref().is_some_and(|known| Arc::ptr_eq(known, trees)) {
            self.cached_trees = old_trees;
            self.visible = old_visible;
            return FollowedTrees { replaced: None };
        }
        let new_visible: [Arc<[VisibleNode]>; 3] = array::from_fn(|index| {
            let section = TREE_SECTIONS.get(index).copied().unwrap_or(ChangeSection::Changes);
            let root_collapsed = self.are_roots_collapsed.get(index).copied().unwrap_or_default();
            let rows = self.collapsed.get(index).map_or_else(Vec::new, |collapsed| trees.section(section).visible(root_collapsed, collapsed));
            Arc::from(rows)
        });
        self.migrate_selections(old_trees.as_deref(), &old_visible, trees, &new_visible, is_other_repository);
        self.visible = new_visible;
        self.cached_trees = Some(Arc::clone(trees));
        self.cached_layout = Some(self.layout.clone());
        FollowedTrees { replaced: replaced_trees(old_trees, old_visible) }
    }

    /// Moves the selection of each section to the row that took its place when where it was has gone (GITCHANGES-055).
    fn migrate_selections(
        &mut self,
        old_trees: Option<&ChangeTrees>,
        old_visible: &[Arc<[VisibleNode]>; 3],
        new_trees: &ChangeTrees,
        new_visible: &[Arc<[VisibleNode]>; 3],
        is_other_repository: bool,
    ) {
        for section in TREE_SECTIONS {
            let index = section_index(section);
            let Some(selected) = self.selected.get(index).and_then(Option::as_ref) else { continue };
            let new_tree = new_trees.section(section);
            if !is_other_repository && selected.is_in(new_tree) {
                continue;
            }
            let next = (|| {
                let old_tree = old_trees?.section(section);
                let old_rows = old_visible.get(index)?;
                let new_rows = new_visible.get(index)?;
                let old_index = old_rows.iter().position(|row| row_matches_selected(old_tree, *row, selected))?;
                let new_keys: HashSet<RowKey<'_>> = new_rows.iter().filter_map(|row| row_key_in(new_tree, *row)).collect();
                old_rows
                    .iter()
                    .skip(old_index.saturating_add(1))
                    .chain(old_rows.get(..old_index).map_or(&[][..], |rows| rows).iter().rev())
                    .filter_map(|row| row_key_in(old_tree, *row))
                    .find(|key| new_keys.contains(key))
                    .map(selected_row_of_key)
            })();
            if let Some(slot) = self.selected.get_mut(index) {
                *slot = next;
            }
        }
    }

    /// Forgets what was expanded and selected, because another repository or no repository is shown (GITCHANGES-055).
    fn reset_controls(&mut self) {
        self.collapsed = array::from_fn(|_| Arc::new(BTreeSet::new()));
        self.are_roots_collapsed = [false; 3];
        self.expanded_sections = [true; 3];
        self.selected = array::from_fn(|_| None);
        self.last_focused = None;
        self.layout.filter.clear();
        self.layout.sorts = [SectionSort::default(); 3];
        self.filter_focused = None;
        self.menu_section = None;
        self.pending_filter_focus = None;
        self.is_stashes_expanded = false;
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
            None if tree.is_empty() || tree.is_flat => return Err(format!("There is no repository row in {}.", section_name(section))),
            None => SelectedRow::Repository,
            Some(path) => tree
                .find_node(path, true)
                .map(|_| SelectedRow::Folder(path.clone()))
                .or_else(|| tree.node(tree.find_node(path, false)?).map(|_| SelectedRow::File(path.clone())))
                .ok_or_else(|| format!("There is no row {path:?} in {}.", section_name(section)))?,
        };
        let mut visibility_changed = self.expanded_sections.get(index).is_some_and(|expanded| !*expanded);
        if let Some(expanded) = self.expanded_sections.get_mut(index) {
            *expanded = true;
        }
        if let Some(path) = place {
            let is_folder_selected = matches!(selected, SelectedRow::Folder(_));
            visibility_changed |= self.expand_around(section, path, !is_folder_selected);
        } else if let Some(slot) = self.are_roots_collapsed.get_mut(index)
            && *slot
        {
            *slot = false;
            visibility_changed = true;
        }
        if let Some(slot) = self.selected.get_mut(index) {
            *slot = Some(selected);
        }
        self.last_focused = Some(section);
        if visibility_changed {
            self.rebuild_section_visible(section);
        }
        Ok(())
    }

    /// Expands the folders that hold the row with the path `path`, so that the row is visible. `include_self` expands the folder at `path` as well.
    /// Returns whether anything that was collapsed became expanded.
    fn expand_around(&mut self, section: ChangeSection, path: &RepositoryPath, include_self: bool) -> bool {
        let index = section_index(section);
        let ancestors = ancestor_paths(path, include_self);
        let mut changed = self.collapsed.get(index).is_some_and(|collapsed| ancestors.iter().any(|ancestor| collapsed.contains(ancestor)));
        if changed && let Some(collapsed) = self.collapsed.get_mut(index) {
            let collapsed = Arc::make_mut(collapsed);
            for ancestor in ancestors {
                let _was_removed = collapsed.remove(&ancestor);
            }
        }
        if let Some(slot) = self.are_roots_collapsed.get_mut(index)
            && *slot
        {
            *slot = false;
            changed = true;
        }
        changed
    }

    /// Collapses or expands the folder row that `place` names in `section`, or the repository row for `None`. Returns whether it changed anything.
    pub(crate) fn toggle_node(&mut self, section: ChangeSection, place: Option<&RepositoryPath>) -> Result<(), String> {
        let Some(trees) = self.cached_trees.as_ref() else { return Err("The repository has not been read.".to_owned()) };
        let tree = trees.section(section);
        let index = section_index(section);
        match place {
            None => {
                if tree.is_empty() || tree.is_flat {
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
                let collapsed = Arc::make_mut(collapsed);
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
        self.rebuild_section_visible(section);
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
                Arc::make_mut(collapsed).extend(folder_paths);
            }
            self.collapsed
                .get(index)
                .and_then(|collapsed| selected.as_ref().and_then(|selected| outermost_collapsed_ancestor(tree, selected, collapsed)).map(SelectedRow::Folder))
        } else {
            if let Some(collapsed) = self.collapsed.get_mut(index) {
                Arc::make_mut(collapsed).clear();
            }
            if let Some(slot) = self.are_roots_collapsed.get_mut(index) {
                *slot = false;
            }
            None
        };
        if let Some(row) = new_selection {
            self.select_row_key(section, row);
        }
        self.rebuild_section_visible(section);
        Ok(())
    }

    /// Sets the selected row of `section`.
    fn select_row_key(&mut self, section: ChangeSection, row: SelectedRow) {
        if let Some(slot) = self.selected.get_mut(section_index(section)) {
            *slot = Some(row);
        }
    }

    /// Rebuilds the visible rows of `section` from the trees that are shown and what is collapsed.
    fn rebuild_section_visible(&mut self, section: ChangeSection) {
        let Some(trees) = self.cached_trees.as_ref() else { return };
        let index = section_index(section);
        let root_collapsed = self.are_roots_collapsed.get(index).copied().unwrap_or_default();
        let Some(collapsed) = self.collapsed.get(index) else { return };
        let rows = trees.section(section).visible(root_collapsed, collapsed);
        if let Some(slot) = self.visible.get_mut(index) {
            *slot = Arc::from(rows);
        }
    }

    /// Returns the selected rows of Changes and Staged Changes, for the commands that act on the selected row (GITCHANGES-090).
    pub(crate) fn selected_rows(&self) -> SelectedRows {
        SelectedRows {
            changes: self.selected(ChangeSection::Changes).map(SelectedRow::selected_path),
            staged: self.selected(ChangeSection::Staged).map(SelectedRow::selected_path),
            unmerged: self.selected(ChangeSection::Unmerged).map(SelectedRow::selected_path),
            last_focused: self.last_focused,
        }
    }
}

/// A row of a tree, borrowed from the tree, for comparing rows of two trees without copying their paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RowKey<'tree> {
    /// The repository row.
    Repository,
    /// A folder row, by the path of its last folder.
    Folder(&'tree RepositoryPath),
    /// A file row, by its path.
    File(&'tree RepositoryPath),
}

/// Returns which row the visible row `row` of `tree` stands for, borrowed from `tree`.
fn row_key_in(tree: &SectionTree, row: VisibleNode) -> Option<RowKey<'_>> {
    match row {
        VisibleNode::Repository => (!tree.is_empty()).then_some(RowKey::Repository),
        VisibleNode::Node(index) => tree.node(index).map(|node| if node.is_folder { RowKey::Folder(&node.path) } else { RowKey::File(&node.path) }),
    }
}

/// Returns which row `key` stands for, copying its path.
fn selected_row_of_key(key: RowKey<'_>) -> SelectedRow {
    match key {
        RowKey::Repository => SelectedRow::Repository,
        RowKey::Folder(path) => SelectedRow::Folder(path.clone()),
        RowKey::File(path) => SelectedRow::File(path.clone()),
    }
}

/// Returns whether the visible row `row` of `tree` is the row `selected`.
fn row_matches_selected(tree: &SectionTree, row: VisibleNode, selected: &SelectedRow) -> bool {
    match (row, selected) {
        (VisibleNode::Repository, SelectedRow::Repository) => !tree.is_empty() && !tree.is_flat,
        (VisibleNode::Repository, SelectedRow::Folder(_) | SelectedRow::File(_)) | (VisibleNode::Node(_), SelectedRow::Repository) => false,
        (VisibleNode::Node(index), SelectedRow::Folder(path)) => tree.node(index).is_some_and(|node| node.is_folder && node.path == *path),
        (VisibleNode::Node(index), SelectedRow::File(path)) => tree.node(index).is_some_and(|node| !node.is_folder && node.path == *path),
    }
}

/// Returns the old trees and visible rows to drop, when there were any.
fn replaced_trees(trees: Option<Arc<ChangeTrees>>, visible: [Arc<[VisibleNode]>; 3]) -> Option<ReplacedTrees> {
    trees.map(|trees| (Some(trees), visible))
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
