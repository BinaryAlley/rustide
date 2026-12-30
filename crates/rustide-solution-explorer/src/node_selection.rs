//! The [`NodeSelection`] type.

use std::sync::Arc;

use rustide_user_interface::{ListRows, ListSelection, SelectionChange};
use rustide_workspace::{NodeId, SolutionTree};

use crate::visible_rows::VisibleRows;

/// The nodes selected in a tree while there are several (FILEOP-140).
///
/// It belongs to the snapshot of the solution that it was made in, and knows the nodes of a later one by their keys. So nothing has to be worked out for all
/// selected nodes when the solution changes, however many there are; a node that is gone is not selected any more, and a new one never is.
#[derive(Debug)]
pub(crate) struct NodeSelection {
    /// The rows of the snapshot that the selected nodes belong to.
    rows: SelectableRows,
    /// Which of them are selected.
    selection: ListSelection<SelectableRows>,
}

impl NodeSelection {
    /// Creates a selection of `nodes`, which `rows` shows. A range that is selected later begins at the last one.
    pub(crate) fn new(rows: &Arc<VisibleRows>, nodes: impl IntoIterator<Item = NodeId>) -> Self {
        let mut created = Self { rows: SelectableRows(Arc::clone(rows)), selection: ListSelection::default() };
        for node_id in nodes {
            if !created.selection.contains(node_id) {
                created.change(rows, node_id, SelectionChange::Toggle);
            }
        }
        created
    }

    /// Returns how many nodes were selected when the selection changed last.
    pub(crate) const fn count(&self) -> usize {
        self.selection.count()
    }

    /// Returns whether the node `node_id` of `tree` is selected.
    pub(crate) fn contains(&self, tree: &Arc<SolutionTree>, node_id: NodeId) -> bool {
        let own_tree = self.rows.0.tree().solution_tree();
        if Arc::ptr_eq(own_tree, tree) {
            return self.selection.contains(node_id);
        }
        tree.node(node_id).and_then(|node| own_tree.find(node.key())).is_some_and(|own| self.selection.contains(own))
    }

    /// Returns the selected nodes that have a row in `rows`, from the top down.
    pub(crate) fn nodes_in(&self, rows: &VisibleRows) -> Vec<NodeId> {
        let own_tree = self.rows.0.tree().solution_tree();
        let tree = rows.tree().solution_tree();
        let is_same_tree = Arc::ptr_eq(own_tree, tree);
        let now = |node_id: NodeId| if is_same_tree { Some(node_id) } else { own_tree.node(node_id).and_then(|node| tree.find(node.key())) };
        let mut placed: Vec<(usize, NodeId)> =
            self.selection.keys().filter_map(now).filter_map(|node_id| rows.row_of(node_id).map(|row| (row, node_id))).collect();
        placed.sort_unstable();
        placed.into_iter().map(|(_, node_id)| node_id).collect()
    }

    /// Returns whether at least two of the selected nodes have a row in `rows`. It looks no further than the second one.
    pub(crate) fn has_several_in(&self, rows: &VisibleRows) -> bool {
        let own_tree = self.rows.0.tree().solution_tree();
        let tree = rows.tree().solution_tree();
        let is_same_tree = Arc::ptr_eq(own_tree, tree);
        let now = |node_id: NodeId| if is_same_tree { Some(node_id) } else { own_tree.node(node_id).and_then(|node| tree.find(node.key())) };
        self.selection.keys().filter_map(now).filter(|node_id| rows.row_of(*node_id).is_some()).take(2).count() == 2
    }

    /// Selects the node `node_id` of `rows` in the way `change` says. The selection has to belong to the same snapshot of the solution as `rows`
    /// ([`Self::follow`]).
    pub(crate) fn change(&mut self, rows: &Arc<VisibleRows>, node_id: NodeId, change: SelectionChange) {
        self.rows = SelectableRows(Arc::clone(rows));
        // What is let go of shares its rows with the tree, which frees them away from the user interface thread.
        drop(self.selection.select(&self.rows, node_id, change));
    }

    /// Selects every row of `rows`.
    pub(crate) fn select_all(&mut self, rows: &Arc<VisibleRows>) {
        self.rows = SelectableRows(Arc::clone(rows));
        drop(self.selection.select_all(&self.rows));
    }

    /// Has the selection belong to the snapshot of the solution that `rows` shows, with `last` as the node that a range begins at when it is selected.
    pub(crate) fn follow(&mut self, rows: &Arc<VisibleRows>, last: Option<NodeId>) {
        if !Arc::ptr_eq(self.rows.0.tree().solution_tree(), rows.tree().solution_tree()) {
            *self = self.kept_in(rows, last);
        }
    }

    /// Returns the selection of those nodes only that have a row in `rows`, with `last` as the node that a range begins at when it is selected.
    pub(crate) fn kept_in(&self, rows: &Arc<VisibleRows>, last: Option<NodeId>) -> Self {
        let mut nodes = self.nodes_in(rows);
        if let Some(place) = nodes.iter().position(|node_id| Some(*node_id) == last) {
            let node_id = nodes.remove(place);
            nodes.push(node_id);
        }
        Self::new(rows, nodes)
    }
}

/// The visible rows of a tree as the selection sees them. Clones share them.
#[derive(Debug, Clone)]
struct SelectableRows(Arc<VisibleRows>);

impl ListRows for SelectableRows {
    type Key = NodeId;

    fn row_count(&self) -> usize {
        self.0.row_count()
    }

    fn key_at(&self, position: usize) -> Option<NodeId> {
        self.0.rows_from(position).next().map(|row| row.node_id)
    }

    fn position(&self, key: NodeId) -> Option<usize> {
        self.0.row_of(key)
    }
}

#[cfg(test)]
#[path = "../tests/unit/node_selection.rs"]
mod tests;
