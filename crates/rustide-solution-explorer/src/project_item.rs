//! The [`ProjectItem`] type.

use std::path::{Path, PathBuf};

use rustide_workspace::{NodeId, NodeKind, ProjectState, SolutionSession, SolutionTree};

use crate::reference_change::file_name;

/// A file or folder of a project, as a node of the tree leads to it, for the commands that rename and delete it.
#[derive(Debug)]
pub(crate) struct ProjectItem {
    /// Its path.
    pub(crate) path: PathBuf,
    /// Its name.
    pub(crate) name: String,
    /// Whether it is a folder.
    pub(crate) is_folder: bool,
    /// Whether the project only links to it.
    pub(crate) is_link: bool,
    /// The node of the folder or project that it is in.
    pub(crate) container: NodeId,
    /// The names of its project, of the folders and of itself, with `/` between them.
    pub(crate) place: String,
    /// The file of its project.
    pub(crate) project_path: PathBuf,
}

/// Why a node stands for no file or folder of a project (FILEOP-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoProjectItem {
    /// The node is not there any more.
    Gone,
    /// The solution file names it: the solution, a solution folder or a file in one, or a project.
    OfSolution,
    /// It is something else, such as a reference.
    Other,
}

impl ProjectItem {
    /// Returns what the node `node_id` of `tree` stands for, when that is a file or folder of a project.
    ///
    /// # Errors
    ///
    /// Returns what the node is instead.
    pub(crate) fn of_node(tree: &SolutionTree, node_id: NodeId) -> Result<Self, NoProjectItem> {
        let node = tree.node(node_id).ok_or(NoProjectItem::Gone)?;
        let is_folder = match node.kind() {
            NodeKind::File(_) => false,
            NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => true,
            NodeKind::Solution | NodeKind::SolutionFolder | NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => {
                return Err(NoProjectItem::OfSolution);
            }
            NodeKind::UnloadedProjectText | NodeKind::Dependencies | NodeKind::DependencyGroup(_) | NodeKind::Dependency(_) => {
                return Err(NoProjectItem::Other);
            }
        };
        let mut container = None;
        let mut names = vec![node.text()];
        let mut above = node.parent().and_then(|parent| Some((parent, tree.node(parent)?)));
        while let Some((parent_id, parent)) = above {
            match parent.kind() {
                // A file can be shown under another one.
                NodeKind::File(_) => {}
                NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => {
                    container = container.or(Some(parent_id));
                    names.push(parent.text());
                }
                NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => {
                    names.push(parent.text());
                    names.reverse();
                    return Ok(Self {
                        path: node.path().ok_or(NoProjectItem::OfSolution)?.clone(),
                        name: node.text().to_owned(),
                        is_folder,
                        is_link: node.is_linked(),
                        container: container.unwrap_or(parent_id),
                        place: names.join("/"),
                        project_path: parent.path().ok_or(NoProjectItem::OfSolution)?.clone(),
                    });
                }
                // The file belongs to the solution itself.
                NodeKind::Solution
                | NodeKind::SolutionFolder
                | NodeKind::UnloadedProjectText
                | NodeKind::Dependencies
                | NodeKind::DependencyGroup(_)
                | NodeKind::Dependency(_) => return Err(NoProjectItem::OfSolution),
            }
            above = parent.parent().and_then(|next| Some((next, tree.node(next)?)));
        }
        Err(NoProjectItem::OfSolution)
    }
}

/// Checks that the project at `project_path` of `session` is loaded, so that something in it can be `done`, such as "renamed".
///
/// # Errors
///
/// Returns the sentence that says why not (FILEOP-011).
pub(crate) fn check_loaded(session: &SolutionSession, project_path: &Path, done: &str) -> Result<(), String> {
    let project = file_name(project_path);
    match session.project_state(project_path) {
        Some(ProjectState::Loaded(_)) => Ok(()),
        Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) => {
            Err(format!("Nothing can be {done} in {project}, because it could not be loaded."))
        }
        Some(ProjectState::Unloaded) => Err(format!("Nothing can be {done} in {project}, because it is unloaded. Reload the project first.")),
        Some(ProjectState::Loading) | None => Err(format!("{project} is still loading.")),
    }
}
