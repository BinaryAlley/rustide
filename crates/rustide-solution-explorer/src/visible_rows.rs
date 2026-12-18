//! The [`VisibleRows`] type.

use std::{collections::HashMap, fmt};

use rustide_workspace::{NodeId, SolutionNode};

use crate::{expansion::Expansion, shown_tree::ShownTree};

/// A visible node and its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleNode {
    /// The node.
    pub(crate) node_id: NodeId,
    /// Its depth; the root is 0.
    pub(crate) depth: usize,
}

/// Which nodes of a tree are visible, at which row.
///
/// There is no list of the rows, which would have to be built again whenever a node is expanded. Each expanded node knows how many rows there are below it
/// instead. Finding a row, finding a node's row and expanding a node take a walk between the root and the node, however many rows there are.
#[derive(Clone)]
pub(crate) struct VisibleRows {
    /// The tree.
    tree: ShownTree,
    /// The nodes that are expanded, also inside a collapsed node, and the parents of those. The root is always expanded (SETREE-011).
    open_nodes: HashMap<NodeId, OpenNode>,
}

/// What is known of a node that is expanded or has an expanded child.
#[derive(Debug, Clone, Default)]
struct OpenNode {
    /// Whether the node is expanded itself.
    is_expanded: bool,
    /// Its children with rows below them, by their position among all its children.
    open_children: Vec<OpenChild>,
    /// The number of rows below all of `open_children`.
    rows_below_children: usize,
}

/// An expanded child of a node.
#[derive(Debug, Clone, Copy)]
struct OpenChild {
    /// Its position among the node's children.
    position: usize,
    /// The number of rows below it.
    row_count: usize,
}

impl OpenNode {
    /// Returns the number of rows below the node, which has `child_count` children.
    const fn rows_below(&self, child_count: usize) -> usize {
        if self.is_expanded { child_count.saturating_add(self.rows_below_children) } else { 0 }
    }

    /// Records that the child at `position` has `row_count` rows below it now.
    fn set_child_rows(&mut self, position: usize, row_count: usize) {
        let found = self.open_children.binary_search_by_key(&position, |child| child.position);
        let previous = found.ok().and_then(|index| self.open_children.get(index)).map_or(0, |child| child.row_count);
        self.rows_below_children = self.rows_below_children.saturating_sub(previous).saturating_add(row_count);
        match (found, row_count) {
            (Ok(index), 0) => {
                self.open_children.remove(index);
            }
            (Ok(index), _) => {
                if let Some(child) = self.open_children.get_mut(index) {
                    child.row_count = row_count;
                }
            }
            (Err(_), 0) => {}
            (Err(index), _) => self.open_children.insert(index, OpenChild { position, row_count }),
        }
    }

    /// Returns the number of rows below the children before the one at `position`.
    fn rows_below_children_before(&self, position: usize) -> usize {
        self.open_children.iter().take_while(|child| child.position < position).map(|child| child.row_count).sum()
    }
}

impl fmt::Debug for VisibleRows {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.rows_from(0)).finish()
    }
}

impl VisibleRows {
    /// Works out which nodes of `tree` are visible when those of `expansion` are expanded. It takes as long as there are expanded nodes, however large the tree
    /// is.
    pub(crate) fn new(tree: ShownTree, expansion: &Expansion) -> Self {
        let mut expanded = expanded_nodes(&tree, expansion);
        // A node's children have higher identifiers, so this order knows the rows below them before those below the node.
        expanded.sort_unstable_by(|first, second| second.cmp(first));
        let mut open_nodes: HashMap<NodeId, OpenNode> = HashMap::with_capacity(expanded.len());
        for node_id in expanded {
            let open_node = open_nodes.entry(node_id).or_default();
            open_node.is_expanded = true;
            let row_count = open_node.rows_below(tree.children(node_id).len());
            let Some((parent, position)) = place_in_parent(&tree, node_id) else { continue };
            let open_parent = open_nodes.entry(parent).or_default();
            open_parent.open_children.push(OpenChild { position, row_count });
            open_parent.rows_below_children = open_parent.rows_below_children.saturating_add(row_count);
        }
        for open_node in open_nodes.values_mut() {
            open_node.open_children.reverse();
        }
        Self { tree, open_nodes }
    }

    /// Returns the tree.
    pub(crate) const fn tree(&self) -> &ShownTree {
        &self.tree
    }

    /// Returns the number of visible rows.
    pub(crate) fn row_count(&self) -> usize {
        self.tree.root().map_or(0, |root| self.rows_below(root).saturating_add(1))
    }

    /// Returns whether the node `node_id` is expanded.
    pub(crate) fn is_expanded(&self, node_id: NodeId) -> bool {
        self.open_nodes.get(&node_id).is_some_and(|open_node| open_node.is_expanded)
    }

    /// Returns the expanded nodes among `node_id` and those below it, whether they are visible or not. It looks at every expanded node, however large the tree
    /// is.
    pub(crate) fn expanded_within(&self, node_id: NodeId) -> Vec<NodeId> {
        let is_within = |start: NodeId| {
            let mut ancestor = Some(start);
            while let Some(current) = ancestor.filter(|current| *current > node_id) {
                ancestor = self.tree.parent(current);
            }
            ancestor == Some(node_id)
        };
        self.open_nodes.iter().filter(|(_, open_node)| open_node.is_expanded).map(|(expanded, _)| *expanded).filter(|expanded| is_within(*expanded)).collect()
    }

    /// Expands the node `node_id` when `is_expanded`, or collapses it otherwise. Nothing happens to the root, which stays expanded, or to a node without
    /// children.
    pub(crate) fn set_expanded(&mut self, node_id: NodeId, is_expanded: bool) {
        if self.tree.children(node_id).is_empty() || Some(node_id) == self.tree.root() {
            return;
        }
        self.open_nodes.entry(node_id).or_default().is_expanded = is_expanded;
        let mut child = node_id;
        while let Some((parent, position)) = place_in_parent(&self.tree, child) {
            let row_count = self.rows_below(child);
            let open_parent = self.open_nodes.entry(parent).or_default();
            open_parent.set_child_rows(position, row_count);
            if !open_parent.is_expanded {
                break;
            }
            child = parent;
        }
    }

    /// Collapses every node except the root.
    pub(crate) fn collapse_all(&mut self) {
        self.open_nodes = self.tree.root().map(|root| (root, OpenNode { is_expanded: true, ..OpenNode::default() })).into_iter().collect();
    }

    /// Returns the visible rows from the one at `index` on, in display order.
    pub(crate) fn rows_from(&self, index: usize) -> RowsFrom<'_> {
        let mut rows = RowsFrom { rows: self, next: None, path: Vec::new() };
        rows.next = self.tree.root().and_then(|root| rows.seek(root, index));
        rows
    }

    /// Returns the row of the node `node_id`, or `None` when it is not visible.
    pub(crate) fn row_of(&self, node_id: NodeId) -> Option<usize> {
        let mut row = 0_usize;
        let mut child = node_id;
        while let Some((parent, position)) = place_in_parent(&self.tree, child) {
            let open_parent = self.open_nodes.get(&parent).filter(|open_parent| open_parent.is_expanded)?;
            row = row.saturating_add(position).saturating_add(1).saturating_add(open_parent.rows_below_children_before(position));
            child = parent;
        }
        (Some(child) == self.tree.root()).then_some(row)
    }

    /// Returns the number of rows below the node `node_id`.
    fn rows_below(&self, node_id: NodeId) -> usize {
        self.open_nodes.get(&node_id).map_or(0, |open_node| open_node.rows_below(self.tree.children(node_id).len()))
    }
}

/// The visible rows from some row on; see [`VisibleRows::rows_from`].
pub(crate) struct RowsFrom<'rows> {
    /// All the rows.
    rows: &'rows VisibleRows,
    /// The next row.
    next: Option<VisibleNode>,
    /// For the next row's node and each of its ancestors but the root, from the top: the children it is one of, and its position among them.
    path: Vec<(&'rows [NodeId], usize)>,
}

impl<'rows> RowsFrom<'rows> {
    /// Goes to the row `index` rows after that of the root, `root`, and returns it, or `None` when there are not that many.
    fn seek(&mut self, root: NodeId, index: usize) -> Option<VisibleNode> {
        let rows: &'rows VisibleRows = self.rows;
        let mut node_id = root;
        let mut remaining = index;
        while remaining > 0 {
            let open_node = rows.open_nodes.get(&node_id).filter(|open_node| open_node.is_expanded)?;
            // The rows after the node's own, then those before the child that is or holds the wanted row.
            remaining = remaining.saturating_sub(1);
            let mut rows_below_earlier = 0_usize;
            let mut position = None;
            for child in &open_node.open_children {
                let child_row = child.position.saturating_add(rows_below_earlier);
                if remaining <= child_row.saturating_add(child.row_count) {
                    position = (remaining >= child_row).then_some((child.position, remaining.saturating_sub(child_row)));
                    break;
                }
                rows_below_earlier = rows_below_earlier.saturating_add(child.row_count);
            }
            let (position, rest) = position.unwrap_or_else(|| (remaining.saturating_sub(rows_below_earlier), 0));
            let children = rows.tree.children(node_id);
            node_id = *children.get(position)?;
            self.path.push((children, position));
            remaining = rest;
        }
        Some(VisibleNode { node_id, depth: self.path.len() })
    }

    /// Returns the row after that of `node_id`, the last one returned.
    fn row_after(&mut self, node_id: NodeId) -> Option<VisibleNode> {
        let children = self.rows.tree.children(node_id);
        if let Some(first) = children.first().filter(|_| self.rows.is_expanded(node_id)) {
            self.path.push((children, 0));
            return Some(VisibleNode { node_id: *first, depth: self.path.len() });
        }
        while let Some((siblings, position)) = self.path.pop() {
            let next_position = position.saturating_add(1);
            if let Some(sibling) = siblings.get(next_position) {
                self.path.push((siblings, next_position));
                return Some(VisibleNode { node_id: *sibling, depth: self.path.len() });
            }
        }
        None
    }
}

impl Iterator for RowsFrom<'_> {
    type Item = VisibleNode;

    fn next(&mut self) -> Option<VisibleNode> {
        let current = self.next.take()?;
        self.next = self.row_after(current.node_id);
        Some(current)
    }
}

/// Returns the nodes of `tree` with children that `expansion` expands, and the root.
fn expanded_nodes(tree: &ShownTree, expansion: &Expansion) -> Vec<NodeId> {
    let Some(root) = tree.root() else { return Vec::new() };
    let has_children = |node_id: &NodeId| !tree.children(*node_id).is_empty();
    match expansion {
        Expansion::Only(keys) => {
            let found = keys.iter().filter_map(|key| tree.solution_tree().find(key));
            found.filter(|node_id| *node_id != root && tree.contains(*node_id) && has_children(node_id)).chain([root]).collect()
        }
        Expansion::AllBut(_) => {
            let is_expanded =
                |node_id: NodeId| node_id == root || tree.solution_tree().node(node_id).map(SolutionNode::key).is_some_and(|key| expansion.is_expanded(key));
            let mut expanded = Vec::new();
            let mut pending = vec![root];
            while let Some(node_id) = pending.pop() {
                pending.extend(tree.children(node_id).iter().copied().filter(has_children));
                if is_expanded(node_id) {
                    expanded.push(node_id);
                }
            }
            expanded
        }
    }
}

/// Returns the parent of `node_id` in `tree` and the position of `node_id` among its children, or `None` for the root and for a node that is not in the tree.
fn place_in_parent(tree: &ShownTree, node_id: NodeId) -> Option<(NodeId, usize)> {
    let parent = tree.parent(node_id)?;
    tree.children(parent).binary_search(&node_id).ok().map(|position| (parent, position))
}

#[cfg(test)]
#[path = "../tests/unit/visible_rows.rs"]
mod tests;
