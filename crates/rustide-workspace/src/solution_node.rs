//! The [`SolutionNode`] type.

use std::path::PathBuf;

use crate::{NodeId, NodeKey, NodeKind};

/// One node of a [`crate::SolutionTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionNode {
    /// Identifies the node across rebuilt trees.
    key: NodeKey,
    /// What the node stands for.
    kind: NodeKind,
    /// The text the tree shows for the node.
    text: String,
    /// The file or folder on disk the node stands for, if any.
    path: Option<PathBuf>,
    /// The node this one is a child of; `None` for the root.
    parent: Option<NodeId>,
    /// The node's children, in display order.
    children: Vec<NodeId>,
}

impl SolutionNode {
    /// Creates a node with no parent and no children.
    pub(crate) const fn new(key: NodeKey, kind: NodeKind, text: String, path: Option<PathBuf>) -> Self {
        Self { key, kind, text, path, parent: None, children: Vec::new() }
    }

    /// Returns the key that identifies the node across rebuilt trees.
    pub const fn key(&self) -> &NodeKey {
        &self.key
    }

    /// Returns what the node stands for.
    pub const fn kind(&self) -> NodeKind {
        self.kind
    }

    /// Returns the text the tree shows for the node.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the file or folder on disk the node stands for, if any.
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Returns the node this one is a child of, or `None` for the root.
    pub const fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// Returns the node's children, in display order.
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// Makes the node a child of `parent`.
    pub(crate) const fn set_parent(&mut self, parent: NodeId) {
        self.parent = Some(parent);
    }

    /// Appends `child` to the node's children.
    pub(crate) fn push_child(&mut self, child: NodeId) {
        self.children.push(child);
    }
}
