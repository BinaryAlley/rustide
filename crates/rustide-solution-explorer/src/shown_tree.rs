//! The [`ShownTree`] type.

use std::sync::Arc;

use rustide_workspace::{NodeId, NodeKey, NodeKind, SearchedTree, SolutionNode, SolutionTree};

use crate::filtered_tree::FilteredTree;

/// The tree the Solution Explorer shows: all of the solution, or what a search found in it. Everything that works with rows takes either.
#[derive(Debug, Clone)]
pub(crate) enum ShownTree {
    /// The whole solution.
    Full(Arc<SolutionTree>),
    /// The matches of a search, with their parents.
    Results(Arc<SearchedTree>),
    /// The files with changes and the nodes above them, while the pending changes filter is on (GITLINK-024).
    Filtered(Arc<FilteredTree>),
}

impl ShownTree {
    /// Returns the snapshot of the solution that the nodes belong to.
    pub(crate) fn solution_tree(&self) -> &Arc<SolutionTree> {
        match self {
            Self::Full(tree) => tree,
            Self::Results(searched) => searched.tree(),
            Self::Filtered(filtered) => filtered.solution_tree(),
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
            Self::Filtered(filtered) => filtered.contains(node_id),
        }
    }

    /// Returns the children of the node `node_id`, in display order, which is also the order of their identifiers.
    pub(crate) fn children(&self, node_id: NodeId) -> &[NodeId] {
        match self {
            Self::Full(tree) => tree.node(node_id).map_or(&[], SolutionNode::children),
            Self::Results(searched) => searched.children(node_id),
            Self::Filtered(filtered) => filtered.children(node_id),
        }
    }

    /// Returns the key by which an [`Expansion`](crate::expansion::Expansion) names the node `node_id`: its own, or that of the row below it for a project that
    /// the user has unloaded. So such a project is collapsed, and once it is loaded again it is expanded as it was before (SECTX-050, SECTX-056).
    pub(crate) fn expansion_key(&self, node_id: NodeId) -> Option<&NodeKey> {
        let tree = self.solution_tree();
        let node = tree.node(node_id)?;
        let below = node.children().first().filter(|_| node.kind() == NodeKind::UnloadedProject).and_then(|child| tree.node(*child));
        Some(below.unwrap_or(node).key())
    }

    /// Returns the node that `key` names in an expansion, as [`Self::expansion_key`] does, or `None` when the tree has none.
    pub(crate) fn node_of_expansion(&self, key: &NodeKey) -> Option<NodeId> {
        let tree = self.solution_tree();
        let found = tree.find(key)?;
        let is_unloaded = |node_id: &NodeId| tree.node(*node_id).is_some_and(|node| node.kind() == NodeKind::UnloadedProject);
        let named = self.parent(found).filter(is_unloaded).or_else(|| Some(found).filter(|node_id| !is_unloaded(node_id)))?;
        Some(named).filter(|node_id| self.contains(*node_id))
    }

    /// Returns the filtered tree, when this is what the pending changes filter shows.
    pub(crate) fn filtered(&self) -> Option<&FilteredTree> {
        match self {
            Self::Filtered(filtered) => Some(filtered),
            Self::Full(_) | Self::Results(_) => None,
        }
    }

    /// Returns whether `other` is this very tree, not one that was made later or for another search.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Full(tree), Self::Full(other_tree)) => Arc::ptr_eq(tree, other_tree),
            (Self::Results(searched), Self::Results(other_searched)) => Arc::ptr_eq(searched, other_searched),
            (Self::Filtered(filtered), Self::Filtered(other_filtered)) => Arc::ptr_eq(filtered, other_filtered),
            (Self::Full(_) | Self::Results(_) | Self::Filtered(_), _) => false,
        }
    }

    /// Returns whether `other` shows the same: all of the solution, what a search found, or the files with changes.
    pub(crate) const fn is_same_view(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Full(_), Self::Full(_)) | (Self::Results(_), Self::Results(_)) | (Self::Filtered(_), Self::Filtered(_)))
    }

    /// Returns the node that `node_id` is a child of, or `None` for the solution.
    pub(crate) fn parent(&self, node_id: NodeId) -> Option<NodeId> {
        self.solution_tree().node(node_id).and_then(SolutionNode::parent)
    }
}
