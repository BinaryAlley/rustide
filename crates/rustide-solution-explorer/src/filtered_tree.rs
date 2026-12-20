//! The [`FilteredTree`] type: the nodes of a solution tree that the pending changes filter shows (GITLINK-024).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rustide_workspace::{NodeId, SolutionNode, SolutionTree};

/// A [`SolutionTree`] limited to the nodes that a filter keeps: the files with changes and the nodes above them. Whatever takes a
/// [`crate::shown_tree::ShownTree`] walks it as it walks the full tree, seeing only these nodes.
#[derive(Debug)]
pub(crate) struct FilteredTree {
    /// The tree whose nodes are shown.
    tree: Arc<SolutionTree>,
    /// The nodes that are shown.
    included: Arc<HashSet<NodeId>>,
    /// The shown children of each shown node, in the tree's display order.
    children: HashMap<NodeId, Vec<NodeId>>,
}

impl FilteredTree {
    /// Creates the tree of the nodes in `included`, which are nodes of `tree`.
    pub(crate) fn new(tree: Arc<SolutionTree>, included: Arc<HashSet<NodeId>>) -> Self {
        let mut ids: Vec<NodeId> = included.iter().copied().collect();
        ids.sort_unstable();
        let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for node_id in ids {
            let Some(parent) = tree.node(node_id).and_then(SolutionNode::parent) else { continue };
            if included.contains(&parent) {
                children.entry(parent).or_default().push(node_id);
            }
        }
        Self { tree, included, children }
    }

    /// Returns the tree whose nodes are shown.
    pub(crate) fn solution_tree(&self) -> &Arc<SolutionTree> {
        &self.tree
    }

    /// Returns the nodes that are shown.
    pub(crate) fn included(&self) -> &Arc<HashSet<NodeId>> {
        &self.included
    }

    /// Returns whether the node `node_id` is shown.
    pub(crate) fn contains(&self, node_id: NodeId) -> bool {
        self.included.contains(&node_id)
    }

    /// Returns the shown children of the node `node_id`, in display order.
    pub(crate) fn children(&self, node_id: NodeId) -> &[NodeId] {
        self.children.get(&node_id).map_or(&[], Vec::as_slice)
    }
}
