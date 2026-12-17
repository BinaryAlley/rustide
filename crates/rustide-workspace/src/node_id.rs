//! The [`NodeId`] type.

/// Identifies a node within one [`crate::SolutionTree`]. It is only meaningful for the tree that returned it; use
/// [`crate::NodeKey`] to find the same node in a later tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(usize);

impl NodeId {
    /// Creates the identifier of the node at `index` in a tree's node list.
    pub(crate) const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Returns the index of the node in its tree's node list.
    pub const fn get(self) -> usize {
        self.0
    }
}
