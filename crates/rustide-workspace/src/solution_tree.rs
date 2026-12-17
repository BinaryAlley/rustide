//! The [`SolutionTree`] type.

use std::path::PathBuf;

use crate::{NodeId, NodeKey, NodeKind, SolutionNode};

/// An immutable snapshot of what the Solution Explorer shows: the solution, its folders, projects, dependencies,
/// folders and files, in display order. A new snapshot with a higher version replaces it whenever something changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionTree {
    /// Every node; the root is the first.
    nodes: Vec<SolutionNode>,
    /// The version of this snapshot. Every rebuild of the same solution gives a higher version.
    version: u64,
}

impl SolutionTree {
    /// Creates a tree holding only its root.
    pub(crate) fn with_root(root: SolutionNode, version: u64) -> Self {
        Self { nodes: vec![root], version }
    }

    /// Returns the root node's identifier.
    #[expect(clippy::unused_self, reason = "the root is a property of a tree; taking self keeps call sites reading as tree.root()")]
    pub const fn root(&self) -> NodeId {
        NodeId::new(0)
    }

    /// Returns the node `node_id`, or `None` when this tree has no such node.
    pub fn node(&self, node_id: NodeId) -> Option<&SolutionNode> {
        self.nodes.get(node_id.get())
    }

    /// Returns the number of nodes in the tree.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the version of this snapshot.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Returns the identifier of the node whose key is `key`, if this tree has one.
    pub fn find(&self, key: &NodeKey) -> Option<NodeId> {
        self.nodes.iter().position(|node| node.key() == key).map(NodeId::new)
    }

    /// Adds a node under `parent` and returns its identifier. A `parent` this tree does not have adds the node to no
    /// parent, which leaves it unreachable.
    pub(crate) fn add_child(&mut self, parent: NodeId, key: NodeKey, kind: NodeKind, text: String, path: Option<PathBuf>) -> NodeId {
        let node_id = NodeId::new(self.nodes.len());
        self.nodes.push(SolutionNode::new(key, kind, text, path));
        if let Some(parent_node) = self.nodes.get_mut(parent.get()) {
            parent_node.push_child(node_id);
        }
        node_id
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_tree.rs"]
mod tests;
