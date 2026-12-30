//! The [`ExplorerTree`] type.

use std::{
    collections::HashSet,
    iter, mem,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::SharedString;
use rustide_user_interface::{RowExpansion, SelectionChange, StatePart, TreeRow, TreeRowMark, TreeStatus};
use rustide_workspace::{NodeId, NodeKey, NodeKind, SearchedTree, SolutionNode, SolutionTree};
use serde_json::{Value, json};

use crate::{
    expansion::Expansion,
    filtered_tree::FilteredTree,
    node_icon::{LINKED_FILE_ARROW, excluded_icon, node_icon},
    node_selection::NodeSelection,
    shown_tree::ShownTree,
    solution_explorer::no_selection,
    tree_paths::keys_at,
    visible_rows::{VisibleNode, VisibleRows},
};

/// A tree as the user works in it: its nodes, which of them are expanded and which one is selected. The full tree and the results of a search are one each, so
/// that what is done in the results changes nothing in the full tree (SESEARCH-051).
#[derive(Debug)]
pub(crate) struct ExplorerTree {
    /// The visible rows, which a selection of several shares.
    rows: Arc<VisibleRows>,
    /// The expanded nodes.
    expansion: Expansion,
    /// The key of the selected node, which stays while the node's project is not loaded (OUTSIDE-062). Of several it is the one selected last.
    selected: Option<NodeKey>,
    /// All selected nodes, while there are several (FILEOP-140).
    several: Option<NodeSelection>,
    /// Whether the tree has at least two of them. Otherwise only the node selected last counts.
    shows_several: bool,
    /// The key of the node that the keys go on from, while that is not the one in [`Self::selected`].
    keyboard_place: Option<NodeKey>,
    /// The key that the selected node gets, because it or a folder above it was renamed in Rustide, until a later snapshot has it.
    renamed_to: Option<NodeKey>,
    /// What is expanded and collapsed while something is worked out for this tree elsewhere.
    changed_meanwhile: ChangedMeanwhile,
}

/// The nodes that the user expands and collapses while rows are worked out in the background, to be expanded and collapsed in those rows too.
#[derive(Debug, Default)]
struct ChangedMeanwhile {
    /// Their keys, in the order of the changes.
    keys: Vec<NodeKey>,
    /// Where the changes begin that the rows of a later snapshot lack. `None` when none are being built, or when so much changed at once that it is not
    /// listed.
    following_from: Option<usize>,
    /// Where the changes begin that the rows with a node and everything below it expanded lack. `None` as for [`Self::following_from`].
    expanding_from: Option<usize>,
}

/// What a row shows that its node does not know.
#[derive(Debug, Clone, Default)]
pub(crate) struct RowDetails {
    /// The status glyph (GITLINK-020).
    pub(crate) status: Option<TreeStatus>,
    /// Whether the row's text is bold, because Start starts it (REFS-030, REFS-045).
    pub(crate) is_bold: bool,
    /// Whether the node was cut (FILEOP-121).
    pub(crate) is_cut: bool,
    /// The tooltip, which shows also when the row's text is not cut off (SETREE-042).
    pub(crate) tooltip: Option<SharedString>,
    /// Whether the one who asks for the row as state may not know what it is.
    pub(crate) is_withheld: bool,
}

/// What Right Arrow or Left Arrow does in a tree (SETREE-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowStep {
    /// Expands this node.
    Expand(NodeId),
    /// Collapses this node.
    Collapse(NodeId),
    /// Selects this node.
    Select(NodeId),
}

impl ExplorerTree {
    /// Creates the full tree `tree`, with every node collapsed and none selected.
    pub(crate) fn full(tree: Arc<SolutionTree>) -> Self {
        let expansion = Expansion::none();
        let rows = VisibleRows::new(ShownTree::Full(tree), &expansion);
        Self::with_rows(rows, expansion)
    }

    /// Creates the results of a search from `rows`, which were built with every node expanded.
    pub(crate) fn results(rows: VisibleRows) -> Self {
        Self::with_rows(rows, Expansion::all())
    }

    /// Creates a tree that shows `rows`, which were built with `expansion` expanded, with nothing selected.
    fn with_rows(rows: VisibleRows, expansion: Expansion) -> Self {
        Self {
            rows: Arc::new(rows),
            expansion,
            selected: None,
            several: None,
            shows_several: false,
            keyboard_place: None,
            renamed_to: None,
            changed_meanwhile: ChangedMeanwhile::default(),
        }
    }

    /// Returns the snapshot of the solution that the nodes belong to.
    pub(crate) fn solution_tree(&self) -> &Arc<SolutionTree> {
        self.rows.tree().solution_tree()
    }

    /// Returns what the search found, when this is the results of one.
    pub(crate) fn searched(&self) -> Option<&SearchedTree> {
        match self.rows.tree() {
            ShownTree::Full(_) | ShownTree::Filtered(_) => None,
            ShownTree::Results(searched) => Some(searched),
        }
    }

    /// Returns the nodes that the pending changes filter shows, when this tree is its result (GITLINK-024).
    pub(crate) fn filtered_included(&self) -> Option<&Arc<HashSet<NodeId>>> {
        self.rows.tree().filtered().map(FilteredTree::included)
    }

    /// Returns the visible rows.
    pub(crate) fn rows(&self) -> &VisibleRows {
        &self.rows
    }

    /// Returns which nodes are expanded.
    pub(crate) const fn expansion(&self) -> &Expansion {
        &self.expansion
    }

    /// Shows the full tree `tree`, a later snapshot, keeping what is expanded and selected, or selecting what is beside a selected node that is gone. Returns
    /// the rows it replaces, for the caller to drop.
    pub(crate) fn follow(&mut self, tree: Arc<SolutionTree>) -> Arc<VisibleRows> {
        self.changed_meanwhile = ChangedMeanwhile::default();
        let replaced = mem::replace(&mut self.rows, Arc::new(VisibleRows::new(ShownTree::Full(tree), &self.expansion)));
        self.select_beside_gone(&replaced);
        replaced
    }

    /// Notes how many of several selected nodes this tree has. Those of a project that is being loaded again are remembered until they are back.
    fn count_several_left(&mut self) {
        self.shows_several = self.several.as_ref().is_some_and(|several| several.has_several_in(&self.rows));
    }

    /// Notes that the file or folder at `old` was renamed to `new` in Rustide, so that it and everything below it stays selected and expanded as it is
    /// (RENAME-037, FILEOP-080). It can be renamed again before a snapshot has the first new name.
    pub(crate) fn note_renamed(&mut self, old: &Path, new: &Path) {
        let Some(new_name) = new.file_name().map(|name| name.to_string_lossy()) else { return };
        for old_key in keys_at(self.solution_tree(), old) {
            // The name is the last part of the key, whatever is in the names before it.
            let Some((parent, _)) = old_key.as_str().rsplit_once('/') else { continue };
            let new_key = NodeKey::from(format!("{parent}/{new_name}").as_str());
            if old_key == new_key {
                continue;
            }
            for key in self.expansion.follow_rename(&old_key, &new_key) {
                self.changed_meanwhile.note(key);
            }
            if let Some(renamed) = self.renamed_to.as_ref().or(self.selected.as_ref()).and_then(|key| key.after_rename(&old_key, &new_key)) {
                self.renamed_to = Some(renamed);
            }
        }
    }

    /// Returns the key that the selected node has now, when it or a folder above it was renamed and this tree has the new name.
    fn key_of_renamed(&mut self) -> Option<NodeKey> {
        self.renamed_to.take().filter(|key| self.find(key).is_some())
    }

    /// Selects what was beside the selected node in `before`, the rows shown until now, when that node is known to be gone: the file itself if it was renamed
    /// in Rustide (RENAME-037, FILEOP-080), its next sibling that is left, else the previous one, else its parent, and beside the parent when that is gone too.
    /// Nothing is expanded for it. A node of a project that is not loaded now is only remembered (OUTSIDE-062, OUTSIDE-064). Of several selected nodes those
    /// that are left stay selected, and nothing is selected beside one that is gone.
    pub(crate) fn select_beside_gone(&mut self, before: &VisibleRows) {
        self.count_several_left();
        let tree = before.tree();
        let Some(key) = self.selected.as_ref().filter(|key| self.find(key).is_none()) else { return };
        let Some(gone) = tree.solution_tree().find(key).filter(|node_id| tree.contains(*node_id)) else { return };
        if self.is_in_unloaded_project(tree, gone) {
            return;
        }
        if let Some(renamed) = self.key_of_renamed() {
            self.selected = Some(renamed);
            return;
        }
        if let Some(left) = self.several.as_ref().and_then(|several| several.nodes_in(&self.rows).first().copied()) {
            self.selected = self.key_of(left);
            return;
        }
        if let Some(above) = self.key_above_hidden(before, gone) {
            self.selected = Some(above);
            return;
        }
        let beside = iter::successors(Some(gone), |node_id| tree.parent(*node_id)).find_map(|node_id| self.key_beside(tree, node_id));
        if beside.is_some() {
            self.selected = beside;
        }
    }

    /// Returns the key of the node in the nearest row above that of the node `gone` in `before`, among those that this tree has too, when `gone` is hidden now
    /// because its project shows only its own files again (SETOOL-025). Otherwise returns `None`.
    fn key_above_hidden(&self, before: &VisibleRows, gone: NodeId) -> Option<NodeKey> {
        let tree = before.tree();
        let is_excluded = |node_id: NodeId| tree.solution_tree().node(node_id).is_some_and(SolutionNode::is_excluded);
        let mut ancestors = iter::successors(tree.parent(gone), |node_id| tree.parent(*node_id)).filter_map(|node_id| tree.solution_tree().node(node_id));
        let project = ancestors.find(|node| matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject))?.path()?;
        if !is_excluded(gone) || self.solution_tree().shown_disk().is_shown_for(project) {
            return None;
        }
        let mut hidden = gone;
        loop {
            // Everything in a hidden folder is hidden with it, so the row above the outermost one is next.
            let outermost = iter::successors(Some(hidden), |node_id| tree.parent(*node_id)).take_while(|node_id| is_excluded(*node_id)).last()?;
            let above = before.rows_from(before.row_of(outermost)?.checked_sub(1)?).next()?.node_id;
            if !is_excluded(above) {
                return tree.solution_tree().node(above).map(SolutionNode::key).filter(|key| self.find(key).is_some()).cloned();
            }
            hidden = above;
        }
    }

    /// Expands the node `node_id` when it is collapsed and holds something that was not read from the disk yet. Returns whether it did.
    pub(crate) fn expand_unread(&mut self, node_id: NodeId) -> bool {
        let is_closed = !self.is_expanded(node_id) && self.solution_tree().unread_nodes().contains(&node_id);
        if is_closed {
            self.set_expanded(node_id, true);
        }
        is_closed
    }

    /// Returns the folders of the nodes that are expanded and hold something that was not read from the disk yet.
    pub(crate) fn unread_open_folders(&self) -> Vec<PathBuf> {
        let unread = self.solution_tree().unread_nodes().iter().filter_map(|node_id| self.node(*node_id));
        let folder_of = |node: &SolutionNode| {
            // The path of a project is that of its file.
            let is_project = matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject);
            node.path().and_then(|path| if is_project { path.parent().map(Path::to_path_buf) } else { Some(path.clone()) })
        };
        unread.filter(|node| self.expansion.is_expanded(node.key())).filter_map(folder_of).collect()
    }

    /// Returns whether the node `node_id` of the earlier tree `tree` was in a project that this one has, but knows no contents of.
    fn is_in_unloaded_project(&self, tree: &ShownTree, node_id: NodeId) -> bool {
        iter::successors(tree.parent(node_id), |parent| tree.parent(*parent))
            .filter_map(|parent| tree.solution_tree().node(parent))
            .filter(|parent| matches!(parent.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject))
            .filter_map(|project| self.solution_tree().find(project.key()))
            .any(|project| !self.solution_tree().is_loaded_project(project))
    }

    /// Returns the key of the node nearest to the node `node_id` of the earlier tree `tree` that this one has too: of its siblings below it, else of those
    /// above it, else of its parent.
    fn key_beside(&self, tree: &ShownTree, node_id: NodeId) -> Option<NodeKey> {
        let parent = tree.parent(node_id)?;
        let siblings = tree.children(parent);
        let place = siblings.iter().position(|sibling| *sibling == node_id)?;
        let (above, below) = siblings.split_at_checked(place)?;
        let candidates = below.iter().chain(above.iter().rev()).copied().chain([parent]);
        candidates.filter_map(|candidate| tree.solution_tree().node(candidate)).map(SolutionNode::key).find(|key| self.find(key).is_some()).cloned()
    }

    /// Returns what is expanded now, to build the rows of a later snapshot with while the user goes on. From here on this lists what is expanded and collapsed,
    /// so that [`Self::finish_following`] need not compare all expanded nodes.
    pub(crate) fn begin_following(&mut self) -> Expansion {
        self.changed_meanwhile.following_from = Some(self.changed_meanwhile.begin());
        self.expansion.clone()
    }

    /// Returns what is expanded now, to work out the rows with more nodes expanded while the user goes on. From here on this lists what is expanded and
    /// collapsed for [`Self::take_changed_while_expanding`], as [`Self::begin_following`] does.
    pub(crate) fn begin_expanding(&mut self) -> Expansion {
        self.changed_meanwhile.expanding_from = Some(self.changed_meanwhile.begin());
        self.expansion.clone()
    }

    /// Returns the nodes expanded and collapsed since [`Self::begin_expanding`], or `None` when they are not listed.
    pub(crate) fn take_changed_while_expanding(&mut self) -> Option<Vec<NodeKey>> {
        let start = self.changed_meanwhile.expanding_from.take()?;
        self.changed_meanwhile.keys.get(start..).map(<[NodeKey]>::to_vec)
    }

    /// Returns whether the changes since [`Self::begin_following`] are listed. They are not when very much was expanded or collapsed at once; the rows are to
    /// be built again then.
    pub(crate) const fn lists_changes(&self) -> bool {
        self.changed_meanwhile.following_from.is_some()
    }

    /// Shows `rows`, those of a later snapshot built with what [`Self::begin_following`] returned, with what was expanded and collapsed since. Returns the rows
    /// they replace, for the caller to drop.
    pub(crate) fn finish_following(&mut self, rows: VisibleRows) -> Arc<VisibleRows> {
        let replaced = mem::replace(&mut self.rows, Arc::new(rows));
        let ChangedMeanwhile { keys, following_from, .. } = mem::take(&mut self.changed_meanwhile);
        self.apply_expansion_of(following_from.and_then(|start| keys.get(start..)).unwrap_or_default());
        self.select_beside_gone(&replaced);
        replaced
    }

    /// Shows `rows`, which were built with `expansion` expanded while the user may have gone on expanding and collapsing nodes. Returns the rows they replace,
    /// for the caller to drop.
    pub(crate) fn replace_rows(&mut self, rows: VisibleRows, expansion: &Expansion) -> Arc<VisibleRows> {
        let replaced = mem::replace(&mut self.rows, Arc::new(rows));
        let changed = self.expansion.changes_since(expansion).unwrap_or_else(|| {
            Arc::make_mut(&mut self.rows).collapse_all();
            self.expansion.changes_since(&Expansion::none()).unwrap_or_default()
        });
        self.apply_expansion_of(&changed);
        replaced
    }

    /// Has the rows show the nodes whose keys are `keys` expanded or collapsed as they are, where the tree has them.
    fn apply_expansion_of(&mut self, keys: &[NodeKey]) {
        for key in keys {
            if let Some(node_id) = self.rows.tree().node_of_expansion(key) {
                Arc::make_mut(&mut self.rows).set_expanded(node_id, self.expansion.is_expanded(key));
            }
        }
    }

    /// Shows `rows` of the same tree, which were built with `expansion` expanded. Returns what was expanded and shown before, for the caller to drop.
    pub(crate) fn replace(&mut self, expansion: Expansion, rows: impl Into<Arc<VisibleRows>>) -> (Expansion, Arc<VisibleRows>) {
        self.changed_meanwhile = ChangedMeanwhile::default();
        (mem::replace(&mut self.expansion, expansion), mem::replace(&mut self.rows, rows.into()))
    }

    /// Returns the node whose key is `key`, visible or inside a collapsed node, if the tree has one.
    pub(crate) fn find(&self, key: &NodeKey) -> Option<NodeId> {
        self.solution_tree().find(key).filter(|node_id| self.rows.tree().contains(*node_id))
    }

    /// Returns the node `node_id`.
    pub(crate) fn node(&self, node_id: NodeId) -> Option<&SolutionNode> {
        self.solution_tree().node(node_id)
    }

    /// Returns the node shown at row `index`.
    pub(crate) fn node_at(&self, index: usize) -> Option<NodeId> {
        self.rows.rows_from(index).next().map(|row| row.node_id)
    }

    /// Returns the selected node, or `None` when none or several are selected or the tree no longer has it.
    pub(crate) fn selected(&self) -> Option<NodeId> {
        if self.is_several_selected() { None } else { self.last_selected() }
    }

    /// Returns the selected node, for a command that acts on one.
    ///
    /// # Errors
    ///
    /// Returns that no node or several are selected.
    pub(crate) fn only_selected(&self) -> Result<NodeId, String> {
        if self.is_several_selected() {
            return Err("several nodes are selected, and this acts on one".to_owned());
        }
        self.last_selected().ok_or_else(no_selection)
    }

    /// Returns the selected node, or the one selected last when there are several.
    pub(crate) fn last_selected(&self) -> Option<NodeId> {
        self.selected.as_ref().and_then(|key| self.find(key))
    }

    /// Returns whether several nodes are selected.
    pub(crate) const fn is_several_selected(&self) -> bool {
        self.shows_several
    }

    /// Returns the several nodes that are selected, or `None` unless the tree has at least two of them.
    fn several_shown(&self) -> Option<&NodeSelection> {
        self.several.as_ref().filter(|_| self.shows_several)
    }

    /// Returns the nodes that are selected, from the top down. While there are several, only those that the tree still has and shows count.
    pub(crate) fn selected_nodes(&self) -> Vec<NodeId> {
        self.several_shown().map_or_else(|| self.last_selected().into_iter().collect(), |several| several.nodes_in(&self.rows))
    }

    /// Returns whether the node `node_id` is selected, alone or with others.
    pub(crate) fn is_selected(&self, node_id: NodeId) -> bool {
        self.several_shown().map_or_else(|| self.last_selected() == Some(node_id), |several| several.contains(self.solution_tree(), node_id))
    }

    /// Returns the node that the keys go on from: the one selected last, unless Ctrl took the place of the keys elsewhere.
    pub(crate) fn keyboard_node(&self) -> Option<NodeId> {
        self.keyboard_place.as_ref().and_then(|key| self.find(key)).or_else(|| self.last_selected())
    }

    /// Returns the row that the keys go on from, or `None` when that node is not visible.
    pub(crate) fn keyboard_row(&self) -> Option<usize> {
        self.keyboard_node().and_then(|node_id| self.rows.row_of(node_id))
    }

    /// Returns the key of the node selected last, whether the tree still has it or not.
    pub(crate) const fn selected_key(&self) -> Option<&NodeKey> {
        self.selected.as_ref()
    }

    /// Returns the row of the selected node, or of the one selected last, or `None` when it is not visible.
    pub(crate) fn selected_row(&self) -> Option<usize> {
        self.last_selected().and_then(|node_id| self.rows.row_of(node_id))
    }

    /// Returns the row that Down Arrow, when `is_down`, or Up Arrow goes to from the selected one: the next one, or the last or first again (SETREE-033).
    pub(crate) fn neighbor_of_selected(&self, is_down: bool) -> Option<NodeId> {
        self.node_at_distance(1, is_down)
    }

    /// Returns the node `distance` rows below the selected one when `is_down`, or above it otherwise, or the last or the first when there are not that many
    /// (SETREE-033, SETREE-035). With nothing selected it is the first.
    pub(crate) fn node_at_distance(&self, distance: usize, is_down: bool) -> Option<NodeId> {
        let last = self.rows.row_count().saturating_sub(1);
        self.node_at(match self.key_row() {
            Some(row) if is_down => row.saturating_add(distance).min(last),
            Some(row) => row.saturating_sub(distance),
            None => 0,
        })
    }

    /// Returns the first visible node, from the selected row on and on from the first row after the last, whose text begins with `word`, without regard to case
    /// (SETREE-037). The selected row itself comes last when `is_after_selected`, and first otherwise. It looks at every visible row at most.
    pub(crate) fn next_beginning_with(&self, word: &str, is_after_selected: bool) -> Option<NodeId> {
        let start = self.key_row().map_or(0, |row| row.saturating_add(usize::from(is_after_selected)));
        let rows = self.rows.rows_from(start).chain(self.rows.rows_from(0).take(start));
        rows.map(|row| row.node_id).find(|node_id| self.node(*node_id).is_some_and(|node| begins_with(node.text(), word)))
    }

    /// Returns the row that the keys go on from: that of the selected node, or of the collapsed node it is inside of.
    fn key_row(&self) -> Option<usize> {
        let mut start = self.keyboard_node();
        while let Some(node_id) = start {
            if let Some(row) = self.rows.row_of(node_id) {
                return Some(row);
            }
            start = self.rows.tree().parent(node_id);
        }
        None
    }

    /// Returns what Right Arrow, when `is_right`, or Left Arrow does to the selected node: Right expands it, or goes to its first child when it is expanded;
    /// Left collapses it, or goes to its parent when it is collapsed or has no children. `None` when there is nothing to do, as always for the solution, which
    /// stays expanded (SETREE-034).
    pub(crate) fn arrow_step(&self, is_right: bool) -> Option<ArrowStep> {
        let selected = self.keyboard_node()?;
        let parent = self.rows.tree().parent(selected)?;
        if !self.has_children(selected) {
            return (!is_right).then_some(ArrowStep::Select(parent));
        }
        match (is_right, self.is_expanded(selected)) {
            // What is in a folder that was just expanded can still be on its way.
            (true, true) => self.rows.tree().children(selected).first().copied().map(ArrowStep::Select),
            (true, false) => Some(ArrowStep::Expand(selected)),
            (false, true) => Some(ArrowStep::Collapse(selected)),
            (false, false) => Some(ArrowStep::Select(parent)),
        }
    }

    /// Selects nothing.
    pub(crate) fn clear_selected(&mut self) {
        self.selected = None;
        self.several = None;
        self.shows_several = false;
        self.keyboard_place = None;
        self.renamed_to = None;
    }

    /// Selects the node `node_id` alone, expanding its ancestors so that it is visible.
    pub(crate) fn select(&mut self, node_id: NodeId) {
        self.show_node(node_id);
        self.clear_selected();
        self.selected = self.key_of(node_id);
    }

    /// Expands the ancestors of the node `node_id`, so that it is visible.
    fn show_node(&mut self, node_id: NodeId) {
        let mut ancestor = self.rows.tree().parent(node_id);
        while let Some(parent) = ancestor {
            if !self.rows.is_expanded(parent) {
                self.set_expanded(parent, true);
            }
            ancestor = self.rows.tree().parent(parent);
        }
    }

    /// Selects the node `node_id` in the way `change` says, expanding its ancestors so that it is visible (FILEOP-140). When it is taken out of the selection,
    /// the keys go on from it, and the selected node nearest to it, first below and then above, counts as the one selected last.
    pub(crate) fn change_selection(&mut self, node_id: NodeId, change: SelectionChange) {
        if change == SelectionChange::Only {
            self.select(node_id);
            return;
        }
        self.show_node(node_id);
        let last = self.last_selected();
        let mut nodes = match self.several.take() {
            Some(mut nodes) => {
                nodes.follow(&self.rows, last);
                nodes
            }
            None => NodeSelection::new(&self.rows, last),
        };
        nodes.change(&self.rows, node_id, change);
        self.set_selection(nodes, node_id);
    }

    /// Selects every visible row. The node selected last stays that one.
    pub(crate) fn select_all(&mut self) {
        let Some(place) = self.key_row().and_then(|row| self.node_at(row)).or_else(|| self.node_at(0)) else { return };
        let mut nodes = NodeSelection::new(&self.rows, [place]);
        nodes.select_all(&self.rows);
        self.set_selection(nodes, place);
    }

    /// Selects `nodes` and no others, expanding their ancestors so that they are visible. The last one counts as the one selected last.
    pub(crate) fn select_nodes(&mut self, nodes: &[NodeId]) {
        let Some(last) = nodes.last() else {
            self.clear_selected();
            return;
        };
        for node_id in nodes {
            self.show_node(*node_id);
        }
        let selection = NodeSelection::new(&self.rows, nodes.iter().copied());
        self.set_selection(selection, *last);
    }

    /// Has the keys go on from the node `node_id`, and leaves the selection as it is. Its ancestors are expanded so that it is visible.
    pub(crate) fn set_keyboard_place(&mut self, node_id: NodeId) {
        self.show_node(node_id);
        self.keyboard_place = self.key_of(node_id).filter(|key| self.selected.as_ref() != Some(key));
    }

    /// Takes the nodes that have no row any more out of a selection of several, since something above them was collapsed. When none is left, the one selected
    /// last stays selected, as a single one does.
    pub(crate) fn keep_shown_selected(&mut self) {
        let Some(nodes) = self.several.take() else { return };
        self.shows_several = false;
        let kept = nodes.kept_in(&self.rows, self.last_selected());
        let last = self.last_selected().filter(|node_id| kept.contains(self.solution_tree(), *node_id));
        if let Some(last) = last.or_else(|| kept.nodes_in(&self.rows).first().copied()) {
            self.set_selection(kept, last);
        }
    }

    /// Has `nodes` selected, after `place` was selected or taken out of them.
    fn set_selection(&mut self, nodes: NodeSelection, place: NodeId) {
        let last = if nodes.contains(self.solution_tree(), place) { Some(place) } else { self.nearest_in(&nodes, place) };
        self.clear_selected();
        self.selected = last.and_then(|node_id| self.key_of(node_id));
        self.keyboard_place = self.key_of(place).filter(|_| last != Some(place));
        self.several = Some(nodes).filter(|selected| selected.count() > 1);
        self.shows_several = self.several.is_some();
    }

    /// Returns the node of `nodes` in the first row below that of the node `place`, or else in the last one above it.
    fn nearest_in(&self, nodes: &NodeSelection, place: NodeId) -> Option<NodeId> {
        let row = self.rows.row_of(place)?;
        let is_selected = |node_id: &NodeId| nodes.contains(self.solution_tree(), *node_id);
        let below = self.rows.rows_from(row.saturating_add(1)).map(|shown| shown.node_id).find(is_selected);
        below.or_else(|| self.rows.rows_from(0).take(row).map(|shown| shown.node_id).filter(is_selected).last())
    }

    /// Returns whether the node `node_id` has children in this tree. In the results of a search only those that match or lead to a match count (SESEARCH-041).
    /// Otherwise a folder counts too that holds something which was not read from the disk yet (SETOOL-024).
    pub(crate) fn has_children(&self, node_id: NodeId) -> bool {
        let is_unread = |tree: &SolutionTree| tree.node(node_id).is_some_and(SolutionNode::has_unread_contents);
        !self.rows.tree().children(node_id).is_empty() || matches!(self.rows.tree(), ShownTree::Full(tree) if is_unread(tree))
    }

    /// Returns whether the tree has the children of the node `node_id` in rows below it once the node itself has one: it has children and is expanded. The
    /// solution always is, though it is not among the nodes that the user expanded (SETREE-011).
    pub(crate) fn shows_children(&self, node_id: NodeId) -> bool {
        self.has_children(node_id) && self.rows.is_expanded(node_id)
    }

    /// Returns whether the user expanded the node `node_id`.
    pub(crate) fn is_expanded(&self, node_id: NodeId) -> bool {
        self.rows.tree().expansion_key(node_id).is_some_and(|key| self.expansion.is_expanded(key))
    }

    /// Expands the node `node_id` when `is_expanded`, or collapses it otherwise.
    pub(crate) fn set_expanded(&mut self, node_id: NodeId, is_expanded: bool) {
        if let Some(key) = self.rows.tree().expansion_key(node_id).cloned() {
            self.expansion.set_expanded(&key, is_expanded);
            Arc::make_mut(&mut self.rows).set_expanded(node_id, is_expanded);
            self.changed_meanwhile.note(key);
        }
    }

    /// Expands the nodes whose keys are `keys` beside those that are expanded already, whether the tree has them yet or not. The rows stay as they are until
    /// this follows a snapshot.
    pub(crate) fn expand_further(&mut self, keys: Arc<HashSet<NodeKey>>) {
        self.changed_meanwhile = ChangedMeanwhile::default();
        self.expansion.expand_further(keys);
    }

    /// Selects the node whose key is `key` alone, as it was selected before, and expands nothing for it.
    pub(crate) fn select_again(&mut self, key: NodeKey) {
        self.clear_selected();
        self.selected = Some(key);
    }

    /// Returns the keys of the selected nodes, with the one selected last at the end. Of more than `limit` it is only that one.
    pub(crate) fn selected_keys(&self, limit: usize) -> Vec<NodeKey> {
        let last = self.selected.clone();
        let several = self.several_shown().filter(|several| several.count() <= limit).map_or_default(|several| several.nodes_in(&self.rows));
        several.into_iter().filter_map(|node_id| self.key_of(node_id)).filter(|key| last.as_ref() != Some(key)).chain(last.clone()).collect()
    }

    /// Collapses every node except the root (SETOOL-007).
    pub(crate) fn collapse_all(&mut self) {
        self.changed_meanwhile = ChangedMeanwhile::default();
        self.expansion = Expansion::none();
        Arc::make_mut(&mut self.rows).collapse_all();
    }

    /// Selects the nearest node above the selected one that has a row, when the selected one has none (SETOOL-007). Of several those that have a row stay.
    pub(crate) fn select_shown(&mut self) {
        self.keep_shown_selected();
        if self.is_several_selected() {
            return;
        }
        if let Some(node_id) = self.key_row().and_then(|row| self.node_at(row)) {
            self.selected = self.key_of(node_id);
            self.keyboard_place = None;
        }
    }

    /// Collapses the node `node_id` and every node below it (SECTX-003).
    pub(crate) fn collapse_descendants(&mut self, node_id: NodeId) {
        if Some(node_id) == self.rows.tree().root() {
            self.collapse_all();
            return;
        }
        self.changed_meanwhile = ChangedMeanwhile::default();
        for expanded in self.rows.expanded_within(node_id) {
            self.set_expanded(expanded, false);
        }
    }

    /// Returns the rows at the indices `range`, as the tree control draws them, asking `details_of` for what each row shows beside its node (GITLINK-020,
    /// GITLINK-022, REFS-030, SETREE-042).
    pub(crate) fn tree_rows(&self, range: Range<usize>, details_of: impl Fn(&SolutionNode) -> RowDetails) -> Vec<TreeRow> {
        self.rows
            .rows_from(range.start)
            .take(range.len())
            .filter_map(|row| self.node(row.node_id).map(|node| self.tree_row(row, node, details_of(node))))
            .collect()
    }

    /// Returns the visible rows of `part` as state, and whether each is a match with its highlighted parts (SESEARCH-082), asking `details_of` for what each
    /// row shows beside its node (GITLINK-023, REFS-030, SETREE-042).
    pub(crate) fn rows_state(&self, part: StatePart, details_of: impl Fn(&SolutionNode) -> RowDetails) -> Vec<Value> {
        let rows = self.rows.rows_from(part.start()).take(part.count());
        part.read_items(rows.filter_map(|row| self.node(row.node_id).map(|node| self.row_state(row, node, &details_of(node)))))
    }

    /// Returns the row `row`, which shows `node` with `details`, as the tree control draws it.
    fn tree_row(&self, row: VisibleNode, node: &SolutionNode, details: RowDetails) -> TreeRow {
        let icon = if node.is_excluded() { Some(excluded_icon(node.kind())) } else { node_icon(node.kind()) };
        TreeRow {
            expansion: self.row_expansion(row),
            highlights: self.searched().and_then(|searched| searched.highlights(row.node_id)).unwrap_or_default().to_vec(),
            status: details.status,
            is_bold: details.is_bold,
            is_cut: details.is_cut,
            tooltip: details.tooltip,
            icon_overlay: node.is_linked().then_some(LINKED_FILE_ARROW),
            mark: self.row_mark(row.node_id, node),
            ..TreeRow::new(row.depth, node.text().to_owned(), icon)
        }
    }

    /// Returns how the row of `node`, the node `node_id`, stands out beside that of the node selected last (FILEOP-140).
    fn row_mark(&self, node_id: NodeId, node: &SolutionNode) -> Option<TreeRowMark> {
        if self.is_several_selected() && self.is_selected(node_id) {
            return Some(TreeRowMark::Selected);
        }
        (self.keyboard_place.as_ref() == Some(node.key())).then_some(TreeRowMark::KeyboardPlace)
    }

    /// Returns the row `row`, which shows `node` with `details`, as state.
    fn row_state(&self, row: VisibleNode, node: &SolutionNode, details: &RowDetails) -> Value {
        let expansion = match (row.depth, self.row_expansion(row)) {
            (0, _) => "root",
            (_, RowExpansion::None) => "none",
            (_, RowExpansion::Expanded) => "expanded",
            (_, RowExpansion::Collapsed) => "collapsed",
        };
        let highlights = self.searched().and_then(|searched| searched.highlights(row.node_id));
        let highlight_states: Vec<Value> =
            highlights.unwrap_or_default().iter().map(|range| json!({ "start": range.start.get(), "end": range.end.get() })).collect();
        json!({
            "key": (!details.is_withheld).then(|| node.key().as_str()),
            "text": (!details.is_withheld).then(|| node.text()),
            "isWithheld": details.is_withheld,
            "depth": row.depth,
            "kind": format!("{:?}", node.kind()),
            "isLinked": node.is_linked(),
            "isExcluded": node.is_excluded(),
            "expansion": expansion,
            "isSelected": self.is_selected(row.node_id),
            "isMatch": highlights.is_some(),
            "highlights": highlight_states,
            "status": details.status.map(TreeStatus::name),
            "isBold": details.is_bold,
            "isCut": details.is_cut,
            "tooltip": details.tooltip.as_deref(),
        })
    }

    /// Returns the chevron of the row `row`. The solution has none (SETREE-011).
    fn row_expansion(&self, row: VisibleNode) -> RowExpansion {
        match (row.depth > 0 && self.has_children(row.node_id), self.rows.is_expanded(row.node_id)) {
            (false, _) => RowExpansion::None,
            (true, true) => RowExpansion::Expanded,
            (true, false) => RowExpansion::Collapsed,
        }
    }

    /// Returns the key of the node `node_id`.
    fn key_of(&self, node_id: NodeId) -> Option<NodeKey> {
        self.node(node_id).map(|node| node.key().clone())
    }
}

impl ChangedMeanwhile {
    /// Returns where the changes from now on begin.
    fn begin(&mut self) -> usize {
        if !self.is_needed() {
            self.keys.clear();
        }
        self.keys.len()
    }

    /// Adds the node whose key is `key`, when anything is being worked out that lacks its change.
    fn note(&mut self, key: NodeKey) {
        if self.is_needed() {
            self.keys.push(key);
        }
    }

    /// Returns whether anything is being worked out that needs the changes.
    const fn is_needed(&self) -> bool {
        self.following_from.is_some() || self.expanding_from.is_some()
    }
}

/// Returns whether `text` begins with `word`, without regard to case.
fn begins_with(text: &str, word: &str) -> bool {
    let mut letters = text.chars().flat_map(char::to_lowercase);
    word.chars().flat_map(char::to_lowercase).all(|letter| letters.next() == Some(letter))
}

#[cfg(test)]
#[path = "../tests/unit/explorer_tree.rs"]
mod tests;
