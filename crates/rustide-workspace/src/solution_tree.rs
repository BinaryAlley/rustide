//! The [`SolutionTree`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{NodeId, NodeKey, NodeKind, SolutionNode, project_tree_builder::normalize_path};

/// The normalized paths of files that belong together, shared by every tree built while they stay the same.
pub(crate) type SharedFiles = Arc<HashSet<PathBuf>>;

/// An immutable snapshot of what the Solution Explorer shows: the solution, its folders, projects, dependencies,
/// folders and files, in display order. A new snapshot with a higher version replaces it whenever something changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionTree {
    /// Every node; the root is the first.
    nodes: Vec<SolutionNode>,
    /// The first node with each key, so that finding a node does not walk the tree.
    nodes_by_key: HashMap<NodeKey, NodeId>,
    /// The version of this snapshot. Every rebuild of the same solution gives a higher version.
    version: u64,
    /// The files the solution file itself names: the solution file, the projects' files and the files in solution folders.
    solution_files: SharedFiles,
    /// The files of each loaded project, by the project's node.
    project_files: HashMap<NodeId, SharedFiles>,
}

impl SolutionTree {
    /// Creates a tree holding only its root.
    pub(crate) fn with_root(root: SolutionNode, version: u64) -> Self {
        let nodes_by_key = HashMap::from([(root.key().clone(), NodeId::new(0))]);
        Self { nodes: vec![root], nodes_by_key, version, solution_files: SharedFiles::default(), project_files: HashMap::new() }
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
        self.nodes_by_key.get(key).copied()
    }

    /// Returns whether the file at `path` is the one the node `node_id` stands for, or belongs to it: to the project, as a
    /// file of its own or a linked one, or to anything in the solution. Nothing belongs to a folder, a solution folder or a
    /// dependency. The answer comes from the projects' shared sets of files, so it does not walk the tree.
    pub fn contains_file(&self, node_id: NodeId, path: &Path) -> bool {
        let Some(node) = self.node(node_id) else { return false };
        let file = normalize_path(path);
        match node.kind() {
            NodeKind::Solution => self.solution_files.contains(&file) || self.project_files.values().any(|files| files.contains(&file)),
            NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::File(_) => {
                node.path().is_some_and(|own| normalize_path(own) == file) || self.project_files.get(&node_id).is_some_and(|files| files.contains(&file))
            }
            NodeKind::SolutionFolder
            | NodeKind::Dependencies
            | NodeKind::DependencyGroup(_)
            | NodeKind::Dependency(_)
            | NodeKind::PropertiesFolder
            | NodeKind::WebRootFolder
            | NodeKind::Folder => false,
        }
    }

    /// Records `files` as the files the solution file itself names.
    pub(crate) fn set_solution_files(&mut self, files: SharedFiles) {
        self.solution_files = files;
    }

    /// Records `files` as the files of the project whose node is `project_node`.
    pub(crate) fn set_project_files(&mut self, project_node: NodeId, files: SharedFiles) {
        self.project_files.insert(project_node, files);
    }

    /// Adds a node under `parent` and returns its identifier. A `parent` this tree does not have adds the node to no
    /// parent, which leaves it unreachable.
    pub(crate) fn add_child(&mut self, parent: NodeId, key: NodeKey, kind: NodeKind, text: String, path: Option<PathBuf>) -> NodeId {
        let node_id = NodeId::new(self.nodes.len());
        self.nodes_by_key.entry(key.clone()).or_insert(node_id);
        let mut node = SolutionNode::new(key, kind, text, path);
        if let Some(parent_node) = self.nodes.get_mut(parent.get()) {
            parent_node.push_child(node_id);
            node.set_parent(parent);
        }
        self.nodes.push(node);
        node_id
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_tree.rs"]
mod tests;
