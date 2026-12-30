//! The [`SelectionSaving`] type.

use std::{
    iter,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::SharedString;
use rustide_user_interface::SelectedKind;
use rustide_workspace::{DependencyGroupKind, NodeId, NodeKind, SolutionTree};

/// What saving the selected node saves (FILECMD-022, FILECMD-025): a file itself, a project its own file and its files,
/// the solution everything in it, and any other node nothing.
///
/// It is made when the selection or the tree changes. The tree knows which files belong to a project or the solution, so an
/// answer is a lookup that never walks the tree.
#[derive(Debug)]
pub(crate) struct SelectionSaving {
    /// The tree the node is in.
    tree: Arc<SolutionTree>,
    /// The selected node.
    node_id: NodeId,
    /// The node's kind.
    kind: NodeKind,
    /// The name the node is saved by.
    name: SharedString,
}

impl SelectionSaving {
    /// Creates what saving the node `node_id` of `tree` saves, or returns `None` when the tree has no such node.
    pub(crate) fn new(tree: Arc<SolutionTree>, node_id: NodeId) -> Option<Self> {
        let node = tree.node(node_id)?;
        let kind = node.kind();
        let file_name = node.path().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned());
        let name = match kind {
            NodeKind::Solution | NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => {
                file_name.unwrap_or_else(|| node.text().to_owned())
            }
            NodeKind::SolutionFolder
            | NodeKind::UnloadedProjectText
            | NodeKind::Dependencies
            | NodeKind::DependencyGroup(_)
            | NodeKind::Dependency(_)
            | NodeKind::PropertiesFolder
            | NodeKind::WebRootFolder
            | NodeKind::Folder
            | NodeKind::File(_) => node.text().to_owned(),
        };
        Some(Self { tree, node_id, kind, name: name.into() })
    }

    /// Returns the name the node is saved by: the file name of a project or the solution, since a file is what gets written,
    /// and the text the tree shows for any other node.
    pub(crate) const fn name(&self) -> &SharedString {
        &self.name
    }

    /// Returns whether the node could ever be saved, which a folder or a dependency cannot.
    pub(crate) const fn is_savable(&self) -> bool {
        is_saved_as_file(self.kind)
    }

    /// Returns what the menus take the node for (MENUBAR-052): a file, a project, also one that could not be loaded, a reference to
    /// a project, or something else.
    pub(crate) const fn selected_kind(&self) -> SelectedKind {
        match self.kind {
            NodeKind::File(_) => SelectedKind::File,
            NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => SelectedKind::Project,
            NodeKind::Dependency(DependencyGroupKind::Projects) => SelectedKind::Reference,
            NodeKind::Solution
            | NodeKind::SolutionFolder
            | NodeKind::UnloadedProjectText
            | NodeKind::Dependencies
            | NodeKind::DependencyGroup(_)
            | NodeKind::Dependency(DependencyGroupKind::Packages | DependencyGroupKind::Analyzers | DependencyGroupKind::Frameworks)
            | NodeKind::PropertiesFolder
            | NodeKind::WebRootFolder
            | NodeKind::Folder => SelectedKind::Other,
        }
    }

    /// Returns the project file of the project that the node is or is in, or `None` when it is in none (ERRORLIST-019).
    pub(crate) fn project(&self) -> Option<PathBuf> {
        let mut nodes = iter::successors(self.tree.node(self.node_id), |node| self.tree.node(node.parent()?));
        nodes.find(|node| matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject))?.path().cloned()
    }

    /// Returns whether saving the node saves the file at `path`.
    pub(crate) fn saves_file(&self, path: &Path) -> bool {
        self.tree.contains_file(self.node_id, path)
    }
}

/// Returns whether a node of `kind` stands for a file that is written when it is saved.
const fn is_saved_as_file(kind: NodeKind) -> bool {
    match kind {
        NodeKind::Solution | NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject | NodeKind::File(_) => true,
        NodeKind::SolutionFolder
        | NodeKind::UnloadedProjectText
        | NodeKind::Dependencies
        | NodeKind::DependencyGroup(_)
        | NodeKind::Dependency(_)
        | NodeKind::PropertiesFolder
        | NodeKind::WebRootFolder
        | NodeKind::Folder => false,
    }
}

#[cfg(test)]
#[path = "../tests/unit/selection_saving.rs"]
mod tests;
