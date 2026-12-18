//! The [`ShownTree`] type.

use std::sync::Arc;

use rustide_workspace::{NodeId, SearchedTree, SolutionNode, SolutionTree};

/// The tree the Solution Explorer shows: all of the solution, or what a search found in it. Everything that works with rows takes either.
#[derive(Debug, Clone)]
pub(crate) enum ShownTree {
    /// The whole solution.
    Full(Arc<SolutionTree>),
    /// The matches of a search, with their parents.
    Results(Arc<SearchedTree>),
}

impl ShownTree {
    /// Returns the snapshot of the solution that the nodes belong to.
    pub(crate) fn solution_tree(&self) -> &Arc<SolutionTree> {
        match self {
            Self::Full(tree) => tree,
            Self::Results(searched) => searched.tree(),
        }
    }

    /// Returns the solution's node, or `None` when a search found nothing.
    pub(crate) fn root(&self) -> Option<NodeId> {
        Some(self.solution_tree().root()).filter(|root| self.contains(*root))
    }

    /// Returns whether the node `node_id` is in the tree, visible or inside a collapsed node.
    pub(crate) fn contains(&self, node_id: NodeId) -> bool {
        match self {
            Self::Full(tree) => tree.node(node_id).is_some(),
            Self::Results(searched) => searched.contains(node_id),
        }
    }

    /// Returns the children of the node `node_id`, in display order, which is also the order of their identifiers.
    pub(crate) fn children(&self, node_id: NodeId) -> &[NodeId] {
        match self {
            Self::Full(tree) => tree.node(node_id).map_or(&[], SolutionNode::children),
            Self::Results(searched) => searched.children(node_id),
        }
    }

    /// Returns the node that `node_id` is a child of, or `None` for the solution.
    pub(crate) fn parent(&self, node_id: NodeId) -> Option<NodeId> {
        self.solution_tree().node(node_id).and_then(SolutionNode::parent)
    }
}
