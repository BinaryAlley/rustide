//! The [`ProjectIndex`] type.

use std::{collections::HashMap, path::Path};

use rustide_platform::normalize_lexically;

use crate::NodeId;

/// The project of every file of a [`SolutionTree`](crate::SolutionTree), for asking about many files: a question takes one step, where asking the tree takes
/// a look at every project. [`SolutionTree::project_index`](crate::SolutionTree::project_index) makes it.
#[derive(Debug)]
pub struct ProjectIndex<'tree> {
    /// The node of the project that each file belongs to, by the normalized path of the file.
    projects: HashMap<&'tree Path, NodeId>,
}

impl<'tree> ProjectIndex<'tree> {
    /// Creates the index of `files`, each a normalized path and the project that it belongs to. Of several for one path the last counts.
    pub(crate) fn new(files: impl Iterator<Item = (&'tree Path, NodeId)>) -> Self {
        Self { projects: files.collect() }
    }

    /// Returns the node of the project that the file at `path` belongs to, the same as [`SolutionTree::project_of`](crate::SolutionTree::project_of) does.
    pub fn project_of(&self, path: &Path) -> Option<NodeId> {
        self.projects.get(normalize_lexically(path).as_path()).copied()
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_index.rs"]
mod tests;
