//! The [`MenuFacts`] type.

use std::{iter, path::Path, sync::Arc};

use rustide_workspace::{FileKind, LoadedProject, NodeId, NodeKind, SolutionNode, SolutionSession, SolutionTree};

use crate::explorer_tree::ExplorerTree;

/// Everything that the context menu of a node depends on, worked out once when the menu is built (SECTX-002, SECTX-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each one is a fact of its own that some rows ask for, and all combinations can occur")]
pub(crate) struct MenuFacts {
    /// What the node stands for.
    pub(crate) kind: NodeKind,
    /// Whether the tree shows what is directly below the node, so that there is something to collapse (SECTX-003).
    pub(crate) is_expanded: bool,
    /// What the node belongs to.
    pub(crate) owner: NodeOwner,
    /// What the node holds.
    pub(crate) contents: NodeContents,
    /// Whether there are tests that the menu's rows for tests could run (SECTX-026).
    pub(crate) has_tests: bool,
    /// Whether the clipboard holds files that can go to the node (SECTX-004).
    pub(crate) can_paste: bool,
    /// Whether it is a file or folder that its project does not include (SECTX-041).
    pub(crate) is_excluded: bool,
    /// Which projects the solution or a solution folder holds that can be unloaded or loaded again.
    pub(crate) held: HeldProjects,
}

/// Which projects the solution or a solution folder holds, also in the solution folders below it, as far as unloading and loading depends on it (SECTX-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct HeldProjects {
    /// Whether there is one that is loaded or being loaded.
    pub(crate) has_loaded: bool,
    /// Whether there is one that the user has unloaded or that failed to load.
    pub(crate) has_not_loaded: bool,
}

/// What a node belongs to, as far as its context menu depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeOwner {
    /// The solution itself: it is the solution, a solution folder or a file in one.
    Solution,
    /// A project of the .NET SDK style, or one that is not loaded, of which the style is not known.
    Project,
    /// A project of the older format (SECTX-030).
    OlderProject,
    /// A project that only links to it, since the file is outside the project's folder (SECTX-040).
    Link,
}

/// What a node holds, as far as its context menu depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeContents {
    /// Nothing that changes the menu.
    Plain,
    /// A solution folder that holds a project that is not unloaded, also in a solution folder below it (SECTX-029).
    Project,
    /// The solution, with a project that failed to load (SECTX-010).
    FailedProject,
    /// A file that other files are nested under (SECTX-003).
    NestedFiles,
}

impl MenuFacts {
    /// Creates the facts of a node of `kind` that belongs to a project of the .NET SDK style, while there are no tests and there is nothing to paste.
    pub(crate) const fn new(kind: NodeKind, is_expanded: bool) -> Self {
        Self {
            kind,
            is_expanded,
            owner: NodeOwner::Project,
            contents: NodeContents::Plain,
            has_tests: false,
            can_paste: false,
            is_excluded: false,
            held: HeldProjects { has_loaded: false, has_not_loaded: false },
        }
    }

    /// Works out the facts of the node `node_id` of `tree`, which shows the solution of `session`, or returns `None` when the tree has no such node.
    ///
    /// `is_any_copied` says whether there is a file or folder on the clipboard for which its argument says so. It is asked only for a node that files can go
    /// to. Apart from the clipboard this looks at the projects, at the nodes above the node and at the solution folders below it, never at the files of a
    /// project.
    pub(crate) fn of_node(
        tree: &ExplorerTree,
        session: &SolutionSession,
        node_id: NodeId,
        is_any_copied: impl FnOnce(&dyn Fn(&Path) -> bool) -> bool,
    ) -> Option<Self> {
        let solution_tree = tree.solution_tree();
        let node = tree.node(node_id)?;
        let kind = node.kind();
        let project_node = iter::successors(Some(node), |below| solution_tree.node(below.parent()?))
            .find(|ancestor| matches!(ancestor.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject));
        let project = project_node.and_then(|above| loaded_project(session, above));
        let owner = match (project_node, project) {
            (None, _) => NodeOwner::Solution,
            (Some(_), _) if node.is_linked() => NodeOwner::Link,
            (Some(_), Some(loaded)) if !loaded.is_sdk_style => NodeOwner::OlderProject,
            (Some(_), _) => NodeOwner::Project,
        };
        let has_tests = if matches!(kind, NodeKind::Solution | NodeKind::Project(_)) {
            session.has_test_project()
        } else {
            kind == NodeKind::File(FileKind::CSharp) && !node.is_excluded() && project.is_some_and(|loaded| loaded.is_test_project)
        };
        let takes_files = matches!(kind, NodeKind::Project(_) | NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder);
        // Between the solution's structure and its projects nothing can be pasted (FILEOP-129), and no folder into itself or below (FILEOP-124).
        let is_inside = |path: &Path| node.path().is_some_and(|own| own.starts_with(path));
        let can_paste = takes_files && project.is_some() && is_any_copied(&|path| !solution_tree.is_solution_item(path) && !is_inside(path));
        let (contents, held) = contents_of(solution_tree, session, node_id, node);
        Some(Self { owner, contents, has_tests, can_paste, is_excluded: node.is_excluded(), held, ..Self::new(kind, tree.shows_children(node_id)) })
    }
}

/// Returns the project that `node` stands for as it was evaluated last, if it ever was.
pub(crate) fn loaded_project<'session>(session: &'session SolutionSession, node: &SolutionNode) -> Option<&'session LoadedProject> {
    session.project_state(node.path()?)?.last_evaluated().map(Arc::as_ref)
}

/// Returns what `node`, the node `node_id` of `tree`, holds, and which projects that can be unloaded or loaded again.
fn contents_of(tree: &SolutionTree, session: &SolutionSession, node_id: NodeId, node: &SolutionNode) -> (NodeContents, HeldProjects) {
    let kind = node.kind();
    if kind == NodeKind::Solution {
        let has_failed = session.has_failed_project();
        let held = HeldProjects { has_loaded: false, has_not_loaded: has_failed || session.has_unloaded_project() };
        (if has_failed { NodeContents::FailedProject } else { NodeContents::Plain }, held)
    } else if kind == NodeKind::SolutionFolder {
        let (mut has_buildable, mut held) = (false, HeldProjects::default());
        for project in projects_in(tree, node_id) {
            has_buildable |= project.kind() != NodeKind::UnloadedProject;
            held.has_loaded |= matches!(project.kind(), NodeKind::Project(_));
            held.has_not_loaded |= !matches!(project.kind(), NodeKind::Project(_));
        }
        (if has_buildable { NodeContents::Project } else { NodeContents::Plain }, held)
    } else if matches!(kind, NodeKind::File(_)) && !node.children().is_empty() {
        (NodeContents::NestedFiles, HeldProjects::default())
    } else {
        (NodeContents::Plain, HeldProjects::default())
    }
}

/// Returns the projects in the solution folder `folder` of `tree` and in those below it, loaded or not. The files of a folder, of which there can be many, come
/// after its folders and projects, so none of them is looked at but the first.
pub(crate) fn projects_in(tree: &SolutionTree, folder: NodeId) -> Vec<&SolutionNode> {
    let mut projects = Vec::new();
    let mut waiting = vec![folder];
    while let Some(node) = waiting.pop().and_then(|node_id| tree.node(node_id)) {
        for (child_id, child) in node.children().iter().filter_map(|child_id| tree.node(*child_id).map(|child| (*child_id, child))) {
            if matches!(child.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject) {
                projects.push(child);
            } else if child.kind() == NodeKind::SolutionFolder {
                waiting.push(child_id);
            } else {
                break;
            }
        }
    }
    projects
}

#[cfg(test)]
#[path = "../tests/unit/menu_facts.rs"]
mod tests;
