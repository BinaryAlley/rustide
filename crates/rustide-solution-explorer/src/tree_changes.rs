//! The nodes of a solution tree that have changed files under them (GITLINK-021, GITLINK-024).

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use rustide_platform::{PathSet, normalize_lexically};
use rustide_workspace::{NodeId, NodeKind, SolutionNode, SolutionTree};

/// The changed file nodes of a solution tree and the nodes above them, worked out from the files with changes that the providers name (GITLINK-021,
/// GITLINK-024). Only files that are nodes of the tree count: a changed file on disk that the solution does not show leaves the nodes above it with the
/// padlock. The paths are compared as the operating system compares paths: where disks usually ignore case, another spelling names the same file.
#[derive(Debug)]
pub(crate) struct TreeChanges {
    /// The tree the nodes belong to.
    tree: Arc<SolutionTree>,
    /// The changed file nodes and every node above them.
    nodes: Arc<HashSet<NodeId>>,
}

impl TreeChanges {
    /// Works out which nodes of `tree` are changed files and which have one below them, among the absolute paths in `changed`. This walks the tree, so it
    /// belongs on a background thread.
    pub(crate) fn compute(tree: Arc<SolutionTree>, changed: &[Arc<[PathBuf]>]) -> Self {
        let paths: PathSet = changed.iter().flat_map(|group| group.iter()).map(|path| normalize_lexically(path)).collect();
        let mut nodes = HashSet::new();
        let mut pending = vec![tree.root()];
        while let Some(node_id) = pending.pop() {
            let Some(node) = tree.node(node_id) else { continue };
            if matches!(node.kind(), NodeKind::File(_)) && node.path().is_some_and(|path| paths.contains(&normalize_lexically(path))) {
                let mut ancestor = Some(node_id);
                while let Some(current) = ancestor {
                    if !nodes.insert(current) {
                        break;
                    }
                    ancestor = tree.node(current).and_then(SolutionNode::parent);
                }
            }
            pending.extend(node.children().iter().copied());
        }
        Self { tree, nodes: Arc::new(nodes) }
    }

    /// Returns the changed file nodes and the nodes above them.
    pub(crate) fn nodes(&self) -> &Arc<HashSet<NodeId>> {
        &self.nodes
    }

    /// Returns whether the node `node_id` is a changed file or has one below it.
    pub(crate) fn contains(&self, node_id: NodeId) -> bool {
        self.nodes.contains(&node_id)
    }

    /// Returns whether these changes were worked out for the tree `tree`.
    pub(crate) fn is_for(&self, tree: &Arc<SolutionTree>) -> bool {
        Arc::ptr_eq(&self.tree, tree)
    }
}
