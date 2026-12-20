//! The [`ExplorerTree`] type.

use std::{collections::HashSet, mem, ops::Range, sync::Arc};

use rustide_user_interface::{RowExpansion, StatePart, TreeRow, TreeStatus};
use rustide_workspace::{NodeId, NodeKey, NodeKind, SearchedTree, SolutionNode, SolutionTree};
use serde_json::{Value, json};

use crate::{
    expansion::Expansion,
    filtered_tree::FilteredTree,
    node_icon::node_icon,
    shown_tree::ShownTree,
    visible_rows::{VisibleNode, VisibleRows},
};

/// A tree as the user works in it: its nodes, which of them are expanded and which one is selected. The full tree and the results of a search are one each, so
/// that what is done in the results changes nothing in the full tree (SESEARCH-051).
#[derive(Debug)]
pub(crate) struct ExplorerTree {
    /// The visible rows.
    rows: VisibleRows,
    /// The expanded nodes.
    expansion: Expansion,
    /// The key of the selected node, which stays when the node goes away for a while.
    selected: Option<NodeKey>,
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
        Self { rows: VisibleRows::new(ShownTree::Full(tree), &expansion), expansion, selected: None }
    }

    /// Creates the results of a search from `rows`, which were built with every node expanded.
    pub(crate) fn results(rows: VisibleRows) -> Self {
        Self { rows, expansion: Expansion::all(), selected: None }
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
    pub(crate) const fn rows(&self) -> &VisibleRows {
        &self.rows
    }

    /// Returns which nodes are expanded.
    pub(crate) const fn expansion(&self) -> &Expansion {
        &self.expansion
    }

    /// Shows the full tree `tree`, a later snapshot, keeping what is expanded and selected. Returns the rows it replaces, for the caller to drop.
    pub(crate) fn follow(&mut self, tree: Arc<SolutionTree>) -> VisibleRows {
        mem::replace(&mut self.rows, VisibleRows::new(ShownTree::Full(tree), &self.expansion))
    }

    /// Shows `rows`, which were built with `expansion` expanded while the user may have gone on expanding and collapsing nodes. Returns the rows they replace,
    /// for the caller to drop.
    pub(crate) fn replace_rows(&mut self, rows: VisibleRows, expansion: &Expansion) -> VisibleRows {
        let replaced = mem::replace(&mut self.rows, rows);
        let changed = self.expansion.changes_since(expansion).unwrap_or_else(|| {
            self.rows.collapse_all();
            self.expansion.changes_since(&Expansion::none()).unwrap_or_default()
        });
        for key in changed {
            if let Some(node_id) = self.find(&key) {
                self.rows.set_expanded(node_id, self.expansion.is_expanded(&key));
            }
        }
        replaced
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

    /// Returns the selected node, or `None` when none is selected or the tree no longer has it.
    pub(crate) fn selected(&self) -> Option<NodeId> {
        self.selected.as_ref().and_then(|key| self.find(key))
    }

    /// Returns the key of the node selected last, whether the tree still has it or not.
    pub(crate) const fn selected_key(&self) -> Option<&NodeKey> {
        self.selected.as_ref()
    }

    /// Returns the row of the selected node, or `None` when it is not visible.
    pub(crate) fn selected_row(&self) -> Option<usize> {
        self.selected().and_then(|node_id| self.rows.row_of(node_id))
    }

    /// Returns the row that Down Arrow, when `is_down`, or Up Arrow goes to from the selected one: the next one, or the last or first again. From a node inside
    /// a collapsed one it goes on from that one, and with nothing selected to the first row (SETREE-033).
    pub(crate) fn neighbor_of_selected(&self, is_down: bool) -> Option<NodeId> {
        let mut start = self.selected();
        while let Some(hidden) = start.filter(|node_id| self.rows.row_of(*node_id).is_none()) {
            start = self.rows.tree().parent(hidden);
        }
        let Some(row) = start.and_then(|node_id| self.rows.row_of(node_id)) else { return self.node_at(0) };
        let neighbor = if is_down { row.saturating_add(1) } else { row.saturating_sub(1) };
        self.node_at(neighbor).or(start)
    }

    /// Returns what Right Arrow, when `is_right`, or Left Arrow does to the selected node: Right expands it, or goes to its first child when it is expanded;
    /// Left collapses it, or goes to its parent when it is collapsed or has no children. `None` when there is nothing to do, as always for the solution, which
    /// stays expanded (SETREE-034).
    pub(crate) fn arrow_step(&self, is_right: bool) -> Option<ArrowStep> {
        let selected = self.selected()?;
        let parent = self.rows.tree().parent(selected)?;
        let first_child = self.rows.tree().children(selected).first().copied();
        match (first_child, self.is_expanded(selected)) {
            (Some(child), true) if is_right => Some(ArrowStep::Select(child)),
            (Some(_), false) if is_right => Some(ArrowStep::Expand(selected)),
            (None, _) if is_right => None,
            (Some(_), true) => Some(ArrowStep::Collapse(selected)),
            (Some(_) | None, _) => Some(ArrowStep::Select(parent)),
        }
    }

    /// Selects nothing.
    pub(crate) fn clear_selected(&mut self) {
        self.selected = None;
    }

    /// Selects the node `node_id`, expanding its ancestors so that it is visible.
    pub(crate) fn select(&mut self, node_id: NodeId) {
        let mut ancestor = self.rows.tree().parent(node_id);
        while let Some(parent) = ancestor {
            self.set_expanded(parent, true);
            ancestor = self.rows.tree().parent(parent);
        }
        self.selected = self.key_of(node_id);
    }

    /// Returns whether the node `node_id` has children in this tree. In the results of a search only those that match or lead to a match count (SESEARCH-041).
    pub(crate) fn has_children(&self, node_id: NodeId) -> bool {
        !self.rows.tree().children(node_id).is_empty()
    }

    /// Returns whether the user expanded the node `node_id`.
    pub(crate) fn is_expanded(&self, node_id: NodeId) -> bool {
        self.node(node_id).is_some_and(|node| self.expansion.is_expanded(node.key()))
    }

    /// Expands the node `node_id` when `is_expanded`, or collapses it otherwise.
    pub(crate) fn set_expanded(&mut self, node_id: NodeId, is_expanded: bool) {
        if let Some(key) = self.key_of(node_id) {
            self.expansion.set_expanded(&key, is_expanded);
            self.rows.set_expanded(node_id, is_expanded);
        }
    }

    /// Collapses every node except the root (SETOOL-007).
    pub(crate) fn collapse_all(&mut self) {
        self.expansion = Expansion::none();
        self.rows.collapse_all();
    }

    /// Collapses the node `node_id` and every node below it (SECTX-003).
    pub(crate) fn collapse_descendants(&mut self, node_id: NodeId) {
        if Some(node_id) == self.rows.tree().root() {
            self.collapse_all();
            return;
        }
        for expanded in self.rows.expanded_within(node_id) {
            self.set_expanded(expanded, false);
        }
    }

    /// Returns the rows at the indices `range`, as the tree control draws them, without status glyphs.
    pub(crate) fn tree_rows(&self, range: Range<usize>) -> Vec<TreeRow> {
        self.tree_rows_with_status(range, |_, _| None)
    }

    /// Returns the rows at the indices `range`, as the tree control draws them, asking `status_of` for the status glyph of each row (GITLINK-020, GITLINK-022).
    pub(crate) fn tree_rows_with_status(&self, range: Range<usize>, status_of: impl Fn(NodeId, &SolutionNode) -> Option<TreeStatus>) -> Vec<TreeRow> {
        self.rows
            .rows_from(range.start)
            .take(range.len())
            .filter_map(|row| self.node(row.node_id).map(|node| self.tree_row(row, node, status_of(row.node_id, node))))
            .collect()
    }

    /// Returns the visible rows of `part` as state, and whether each is a match with its highlighted parts (SESEARCH-082), asking `status_of` for each row's
    /// status (GITLINK-023).
    pub(crate) fn rows_state(&self, part: StatePart, status_of: &impl Fn(NodeId, &SolutionNode) -> Option<TreeStatus>) -> Vec<Value> {
        self.rows
            .rows_from(part.start())
            .take(part.count())
            .filter_map(|row| self.node(row.node_id).map(|node| self.row_state(row, node, status_of(row.node_id, node))))
            .collect()
    }

    /// Returns the row `row`, which shows `node`, as the tree control draws it.
    fn tree_row(&self, row: VisibleNode, node: &SolutionNode, status: Option<TreeStatus>) -> TreeRow {
        TreeRow {
            expansion: self.row_expansion(row),
            is_bold: node.kind() == NodeKind::Solution,
            highlights: self.searched().and_then(|searched| searched.highlights(row.node_id)).unwrap_or_default().to_vec(),
            status,
            ..TreeRow::new(row.depth, node.text().to_owned(), node_icon(node.kind()))
        }
    }

    /// Returns the row `row`, which shows `node`, as state.
    fn row_state(&self, row: VisibleNode, node: &SolutionNode, status: Option<TreeStatus>) -> Value {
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
            "key": node.key().as_str(),
            "text": node.text(),
            "depth": row.depth,
            "kind": format!("{:?}", node.kind()),
            "expansion": expansion,
            "isSelected": self.selected.as_ref() == Some(node.key()),
            "isMatch": highlights.is_some(),
            "highlights": highlight_states,
            "status": status.map(TreeStatus::name),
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

#[cfg(test)]
#[path = "../tests/unit/explorer_tree.rs"]
mod tests;
