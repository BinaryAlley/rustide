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
    /// Whether the node is a file from outside the folder of its project.
    is_linked: bool,
    /// Whether the node is a file or folder on the disk that its project does not include.
    is_excluded: bool,
    /// Whether the folder of the node holds something that was not read yet.
    has_unread_contents: bool,
    /// The node this one is a child of; `None` for the root.
    parent: Option<NodeId>,
    /// The node's children, in display order.
    children: Vec<NodeId>,
}

impl SolutionNode {
    /// Creates a node with no parent and no children.
    pub(crate) const fn new(key: NodeKey, kind: NodeKind, text: String, path: Option<PathBuf>) -> Self {
        Self { key, kind, text, path, is_linked: false, is_excluded: false, has_unread_contents: false, parent: None, children: Vec::new() }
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

    /// Returns whether the node is a file of a project that lies outside the folder of the project file (SETREE-043).
    pub const fn is_linked(&self) -> bool {
        self.is_linked
    }

    /// Returns whether the node is a file or folder in the folder of a project that the project does not include, which shows with Show All Files only
    /// (SETOOL-024).
    pub const fn is_excluded(&self) -> bool {
        self.is_excluded
    }

    /// Returns whether the node stands for a folder that holds something, or a project with such a folder, which was not read from the disk yet because nobody
    /// has opened it. Its children may be incomplete until then.
    pub const fn has_unread_contents(&self) -> bool {
        self.has_unread_contents
    }

    /// Returns the node this one is a child of, or `None` for the root.
    pub const fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// Returns the node's children, in display order.
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// Makes the node a file from outside the folder of its project.
    pub(crate) const fn mark_linked(&mut self) {
        self.is_linked = true;
    }

    /// Makes the node a file or folder that its project does not include.
    pub(crate) const fn mark_excluded(&mut self) {
        self.is_excluded = true;
    }

    /// Notes that the folder of the node holds something that was not read yet.
    pub(crate) const fn mark_unread(&mut self) {
        self.has_unread_contents = true;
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
