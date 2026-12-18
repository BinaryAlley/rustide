//! Flattening the tree into the rows that are visible.

use std::collections::HashSet;

use rustide_workspace::{NodeId, NodeKey, SolutionTree};

/// A visible node and its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleNode {
    /// The node.
    pub(crate) node_id: NodeId,
    /// Its depth; the root is 0.
    pub(crate) depth: usize,
}

/// Returns the nodes of `tree` that are visible when the nodes whose keys are in `expanded` are expanded, in display
/// order. The root is always expanded (SETREE-011).
pub(crate) fn visible_nodes(tree: &SolutionTree, expanded: &HashSet<NodeKey>) -> Vec<VisibleNode> {
    let mut visible = Vec::new();
    let mut pending = vec![VisibleNode { node_id: tree.root(), depth: 0 }];
    while let Some(entry) = pending.pop() {
        let Some(node) = tree.node(entry.node_id) else { continue };
        visible.push(entry);
        if entry.depth == 0 || expanded.contains(node.key()) {
            pending.extend(node.children().iter().rev().map(|child| VisibleNode { node_id: *child, depth: entry.depth + 1 }));
        }
    }
    visible
}

/// Returns the keys of `node_id` and of every node below it in `tree`.
pub(crate) fn subtree_keys(tree: &SolutionTree, node_id: NodeId) -> Vec<NodeKey> {
    let mut keys = Vec::new();
    let mut pending = vec![node_id];
    while let Some(current) = pending.pop() {
        if let Some(node) = tree.node(current) {
            keys.push(node.key().clone());
            pending.extend(node.children().iter().copied());
        }
    }
    keys
}

#[cfg(test)]
#[path = "../tests/unit/visible_rows.rs"]
mod tests;
