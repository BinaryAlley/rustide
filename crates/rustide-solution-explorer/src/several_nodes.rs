//! The [`SeveralNodes`] type.

use std::{
    iter,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_user_interface::SelectedKind;
use rustide_workspace::{DependencyGroupKind, FileKind, NodeId, NodeKind, SolutionNode, SolutionSession, SolutionTree};

use crate::menu_facts::{NodeOwner, loaded_project};

/// Several selected nodes and what they have in common, on which their context menu depends (SECTX-023, SECTX-024, SECTX-042, SECTX-043).
///
/// It is worked out once for a selection, when something first asks for it, since it looks at every selected node.
#[derive(Debug)]
pub(crate) struct SeveralNodes {
    /// The snapshot of the solution that the nodes belong to.
    tree: Arc<SolutionTree>,
    /// The nodes, from the top down.
    nodes: Vec<NodeId>,
    /// What they have in common.
    common: CommonFacts,
}

/// What several selected nodes have in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each flag is an independent fact that a row of the menu goes by")]
pub(crate) struct CommonFacts {
    /// What kind of nodes they are.
    pub(crate) kind: CommonKind,
    /// How they are taken away.
    pub(crate) removal: CommonRemoval,
    /// Whether each one is of a project and in its folder, so that it can be taken out of the project (SECTX-039, SECTX-040).
    pub(crate) can_all_be_excluded: bool,
    /// Whether each one is in the folder of a project that does not include it (SECTX-041).
    pub(crate) can_all_be_included: bool,
    /// Whether each file among them has tests that could be run (SECTX-026).
    pub(crate) has_tests: bool,
    /// Whether there are exactly two, as a comparison needs.
    pub(crate) are_two: bool,
    /// Whether each one is a loaded project or something in one, or the solution (SETOOL-002, SETOOL-023).
    pub(crate) are_in_loaded_projects: bool,
}

/// What kind of nodes several selected ones are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommonKind {
    /// Files.
    Files,
    /// Folders of projects.
    Folders,
    /// Files and folders of projects.
    FilesAndFolders,
    /// Projects that did not fail to load.
    Projects,
    /// Projects that failed to load.
    FailedProjects,
    /// Projects that the user has unloaded (SECTX-054).
    UnloadedProjects,
    /// Solution folders.
    SolutionFolders,
    /// References to projects, and packages.
    References,
    /// Others that all have source control and properties in their menus.
    Changeable,
    /// Others that all have properties in their menus.
    WithProperties,
    /// Others, which have nothing in common.
    Different,
}

/// How several selected nodes are taken away (FILEOP-141).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommonRemoval {
    /// All are deleted from the disk.
    Delete,
    /// All are only taken out of the solution or the project.
    Remove,
    /// Some are deleted and others removed, or some are neither, so it cannot be done for all.
    Mixed,
}

/// What the nodes with one parent have in common, so that it is worked out once for all of them.
#[derive(Debug, Clone, Copy)]
struct Surroundings {
    /// The parent.
    parent: Option<NodeId>,
    /// Whether they are below a project.
    is_in_project: bool,
    /// Whether that project is loaded.
    is_loaded: bool,
    /// Whether that project has tests.
    has_tests: bool,
}

impl SeveralNodes {
    /// Works out what `nodes` of `tree`, the solution of `session`, have in common.
    pub(crate) fn new(tree: &Arc<SolutionTree>, session: &SolutionSession, nodes: Vec<NodeId>) -> Self {
        let common = CommonFacts::of_nodes(tree, session, &nodes);
        Self { tree: Arc::clone(tree), nodes, common }
    }

    /// Returns what they have in common.
    pub(crate) const fn common(&self) -> CommonFacts {
        self.common
    }

    /// Returns what the menus take the nodes for (MENUBAR-052).
    pub(crate) const fn selected_kind(&self) -> SelectedKind {
        match self.common.kind {
            CommonKind::Files => SelectedKind::File,
            CommonKind::Projects | CommonKind::FailedProjects | CommonKind::UnloadedProjects => SelectedKind::Project,
            CommonKind::References => SelectedKind::Reference,
            CommonKind::Folders
            | CommonKind::FilesAndFolders
            | CommonKind::SolutionFolders
            | CommonKind::Changeable
            | CommonKind::WithProperties
            | CommonKind::Different => SelectedKind::Other,
        }
    }

    /// Returns whether saving the nodes could ever save something (FILECMD-025).
    pub(crate) fn is_savable(&self) -> bool {
        self.found().any(|(_, node)| is_saved(node.kind()))
    }

    /// Returns whether saving the nodes saves the file at `path` (FILECMD-022).
    pub(crate) fn saves_file(&self, path: &Path) -> bool {
        let name = path.file_name();
        self.found().any(|(node_id, node)| {
            // A file can only be that one when it has its name, which is quick to tell for each of very many.
            let is_other_file = matches!(node.kind(), NodeKind::File(_)) && node.path().and_then(|own| own.file_name()) != name;
            !is_other_file && is_saved(node.kind()) && self.tree.contains_file(node_id, path)
        })
    }

    /// Returns the nodes with their identifiers.
    fn found(&self) -> impl Iterator<Item = (NodeId, &SolutionNode)> {
        self.nodes.iter().filter_map(|node_id| self.tree.node(*node_id).map(|node| (*node_id, node)))
    }
}

impl CommonFacts {
    /// Works out what `nodes` of `tree`, the solution of `session`, have in common.
    fn of_nodes(tree: &SolutionTree, session: &SolutionSession, nodes: &[NodeId]) -> Self {
        let mut kind = None;
        let mut removal = None;
        let mut around: Option<Surroundings> = None;
        let mut common = Self {
            kind: CommonKind::Different,
            removal: CommonRemoval::Mixed,
            can_all_be_excluded: !nodes.is_empty(),
            can_all_be_included: !nodes.is_empty(),
            has_tests: true,
            are_two: nodes.len() == 2,
            are_in_loaded_projects: true,
        };
        let mut has_file = false;
        for node in nodes.iter().filter_map(|node_id| tree.node(*node_id)) {
            let surroundings = match around.filter(|known| known.parent == node.parent()) {
                Some(known) => known,
                None => Surroundings::of_node(tree, session, node),
            };
            around = Some(surroundings);
            let own_kind = kind_of(node.kind());
            kind = Some(kind.map_or(own_kind, |before: CommonKind| before.with(own_kind)));
            let is_file = matches!(node.kind(), NodeKind::File(_));
            let owner = surroundings.owner_of(node);
            let own_removal = removal_of(own_kind, owner);
            removal = Some(if removal.is_none_or(|before| before == own_removal) { own_removal } else { CommonRemoval::Mixed });
            let is_own_item = matches!(own_kind, CommonKind::Files | CommonKind::Folders) && owner == NodeOwner::Project;
            common.can_all_be_excluded &= is_own_item && !node.is_excluded();
            common.can_all_be_included &= is_own_item && node.is_excluded();
            common.has_tests &= !is_file || (node.kind() == NodeKind::File(FileKind::CSharp) && !node.is_excluded() && surroundings.has_tests);
            has_file |= is_file;
            let is_loaded = if matches!(node.kind(), NodeKind::Project(_)) { loaded_project(session, node).is_some() } else { surroundings.is_loaded };
            common.are_in_loaded_projects &= is_loaded || node.kind() == NodeKind::Solution;
        }
        common.has_tests &= has_file;
        common.kind = kind.unwrap_or(CommonKind::Different);
        common.removal = removal.unwrap_or(CommonRemoval::Mixed);
        common
    }
}

impl CommonKind {
    /// Returns what nodes of this kind and of the kind `other` are together.
    fn with(self, other: Self) -> Self {
        let is_item = |kind: Self| matches!(kind, Self::Files | Self::Folders | Self::FilesAndFolders);
        if self == other {
            self
        } else if is_item(self) && is_item(other) {
            Self::FilesAndFolders
        } else if self.is_changeable() && other.is_changeable() {
            Self::Changeable
        } else if self.has_properties() && other.has_properties() {
            Self::WithProperties
        } else {
            Self::Different
        }
    }

    /// Returns whether the menus of such nodes have the submenu of source control, and Properties.
    const fn is_changeable(self) -> bool {
        matches!(self, Self::Files | Self::Folders | Self::FilesAndFolders | Self::Projects | Self::Changeable)
    }

    /// Returns whether the menus of such nodes have Properties.
    const fn has_properties(self) -> bool {
        self.is_changeable() || matches!(self, Self::SolutionFolders | Self::References | Self::WithProperties)
    }
}

impl Surroundings {
    /// Works out the surroundings of `node` of `tree`, the solution of `session`.
    fn of_node(tree: &SolutionTree, session: &SolutionSession, node: &SolutionNode) -> Self {
        let parent = node.parent();
        let mut above = iter::successors(parent.and_then(|node_id| tree.node(node_id)), |below| tree.node(below.parent()?));
        let project = above.find(|ancestor| matches!(ancestor.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject));
        let loaded = project.and_then(|found| loaded_project(session, found));
        Self { parent, is_in_project: project.is_some(), is_loaded: loaded.is_some(), has_tests: loaded.is_some_and(|known| known.is_test_project) }
    }

    /// Returns what `node`, which has these surroundings, belongs to. The two formats of projects are not told apart.
    const fn owner_of(self, node: &SolutionNode) -> NodeOwner {
        match (self.is_in_project, node.is_linked()) {
            (false, _) => NodeOwner::Solution,
            (true, true) => NodeOwner::Link,
            (true, false) => NodeOwner::Project,
        }
    }
}

/// Returns the paths of `nodes` of `tree`, or `None` when one of them stands for nothing on the disk.
pub(crate) fn paths_of(tree: &SolutionTree, nodes: &[NodeId]) -> Option<Vec<PathBuf>> {
    nodes.iter().map(|node_id| tree.node(*node_id)?.path().cloned()).collect()
}

/// Returns the kind of several nodes that are all of `kind`.
const fn kind_of(kind: NodeKind) -> CommonKind {
    match kind {
        NodeKind::File(_) => CommonKind::Files,
        NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => CommonKind::Folders,
        NodeKind::Project(_) => CommonKind::Projects,
        NodeKind::FailedProject => CommonKind::FailedProjects,
        NodeKind::UnloadedProject => CommonKind::UnloadedProjects,
        NodeKind::SolutionFolder => CommonKind::SolutionFolders,
        NodeKind::Dependency(DependencyGroupKind::Projects | DependencyGroupKind::Packages) => CommonKind::References,
        // There is one solution, so it is never all that is selected.
        NodeKind::Solution => CommonKind::Changeable,
        NodeKind::UnloadedProjectText
        | NodeKind::Dependencies
        | NodeKind::DependencyGroup(_)
        | NodeKind::Dependency(DependencyGroupKind::Analyzers | DependencyGroupKind::Frameworks) => CommonKind::Different,
    }
}

/// Returns how a node of `kind` that belongs to `owner` is taken away (FILEOP-007).
const fn removal_of(kind: CommonKind, owner: NodeOwner) -> CommonRemoval {
    match (kind, owner) {
        (CommonKind::Files | CommonKind::Folders, NodeOwner::Project | NodeOwner::OlderProject) => CommonRemoval::Delete,
        (
            CommonKind::Files
            | CommonKind::Projects
            | CommonKind::FailedProjects
            | CommonKind::UnloadedProjects
            | CommonKind::SolutionFolders
            | CommonKind::References,
            _,
        ) => CommonRemoval::Remove,
        (CommonKind::Folders | CommonKind::FilesAndFolders | CommonKind::Changeable | CommonKind::WithProperties | CommonKind::Different, _) => {
            CommonRemoval::Mixed
        }
    }
}

/// Returns whether a node of `kind` is written when it is saved.
const fn is_saved(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::Solution | NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject | NodeKind::File(_))
}

#[cfg(test)]
#[path = "../tests/unit/several_nodes.rs"]
mod tests;
