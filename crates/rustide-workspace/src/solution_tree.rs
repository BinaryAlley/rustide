//! The [`SolutionTree`] type.

use std::{
    collections::{HashMap, HashSet},
    iter,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::normalize_lexically;

use crate::{FileNestingChoice, NodeId, NodeKey, NodeKind, ProjectIndex, ShownDisk, SolutionNode};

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
    /// Every project, in the order of their names.
    projects_by_name: Vec<NamedProject>,
    /// How the files of the projects nest.
    file_nesting: FileNestingChoice,
    /// Which projects show all files of their folders, and what is known of those.
    shown_disk: Arc<ShownDisk>,
    /// The nodes whose folders hold something that was not read yet.
    unread_nodes: Vec<NodeId>,
}

/// A project among the others of its solution. The order is that of the names, ignoring case, then of the paths.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct NamedProject {
    /// The project's name in lower case.
    lower_case_name: String,
    /// The normalized path of the project file.
    path: PathBuf,
    /// The project's node.
    node_id: NodeId,
}

impl SolutionTree {
    /// Creates a tree holding only its root.
    pub(crate) fn with_root(root: SolutionNode, version: u64) -> Self {
        let nodes_by_key = HashMap::from([(root.key().clone(), NodeId::new(0))]);
        Self {
            nodes: vec![root],
            nodes_by_key,
            version,
            solution_files: SharedFiles::default(),
            project_files: HashMap::new(),
            projects_by_name: Vec::new(),
            file_nesting: FileNestingChoice::default(),
            shown_disk: Arc::default(),
            unread_nodes: Vec::new(),
        }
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

    /// Returns how the files of the projects nest in this tree.
    pub const fn file_nesting(&self) -> FileNestingChoice {
        self.file_nesting
    }

    /// Returns which projects show all files of their folders in this tree, and what is known of those (SETOOL-024).
    pub const fn shown_disk(&self) -> &Arc<ShownDisk> {
        &self.shown_disk
    }

    /// Returns the nodes whose folders hold something that was not read yet ([`SolutionNode::has_unread_contents`]).
    pub fn unread_nodes(&self) -> &[NodeId] {
        &self.unread_nodes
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
        let file = normalize_lexically(path);
        match node.kind() {
            NodeKind::Solution => self.solution_files.contains(&file) || self.project_files.values().any(|files| files.contains(&file)),
            NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject | NodeKind::File(_) => {
                node.path().is_some_and(|own| normalize_lexically(own) == file) || self.project_files.get(&node_id).is_some_and(|files| files.contains(&file))
            }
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

    /// Returns whether the solution file itself names the file at `path`, as it does the files in solution folders and the projects' files. This is a lookup.
    pub fn is_solution_item(&self, path: &Path) -> bool {
        self.solution_files.contains(&normalize_lexically(path))
    }

    /// Returns the place of the project that the file at `path` belongs to among all projects of the solution in the order of their names, ignoring case,
    /// counted from 0, or `None` when it belongs to none. A project file belongs to its own project, whether that is loaded or not; any other file that
    /// belongs to several projects counts for the first of them. The answer takes a look at every project's shared set of files at most, so it does not walk
    /// the tree.
    pub fn project_position(&self, path: &Path) -> Option<usize> {
        let file = normalize_lexically(path);
        self.projects_by_name
            .iter()
            .position(|project| project.path == file)
            .or_else(|| self.projects_by_name.iter().position(|project| self.project_files.get(&project.node_id).is_some_and(|files| files.contains(&file))))
    }

    /// Returns the node of the project that the file at `path` belongs to, the one of [`Self::project_position`].
    pub fn project_of(&self, path: &Path) -> Option<NodeId> {
        self.project_position(path).and_then(|position| self.projects_by_name.get(position)).map(|project| project.node_id)
    }

    /// Returns whether the node `node_id` is a project whose contents this tree knows: not one that is still loading or could not be loaded.
    pub fn is_loaded_project(&self, node_id: NodeId) -> bool {
        self.project_files.contains_key(&node_id)
    }

    /// Returns the files of the solution's projects in the order in which the tree shows them, those in solution folders where their folders are. It looks at
    /// the solution folders and projects alone, not at what the projects hold.
    pub fn projects_in_order(&self) -> impl Iterator<Item = &Path> {
        let mut waiting = vec![self.root()];
        iter::from_fn(move || {
            let node = self.node(waiting.pop()?)?;
            if matches!(node.kind(), NodeKind::Solution | NodeKind::SolutionFolder) {
                waiting.extend(node.children().iter().rev());
            }
            Some(node)
        })
        .filter(|node| matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject))
        .filter_map(|node| node.path().map(PathBuf::as_path))
    }

    /// Returns an index that answers [`Self::project_of`] in one step, for asking about many files. Making it takes a look at every file of every project, so
    /// it is work for the background.
    pub fn project_index(&self) -> ProjectIndex<'_> {
        let own = self.projects_by_name.iter().rev().map(|project| (project.path.as_path(), project.node_id));
        let held = self.projects_by_name.iter().rev().flat_map(|project| {
            let files = self.project_files.get(&project.node_id).into_iter().flat_map(|files| files.iter());
            files.map(|file| (file.as_path(), project.node_id))
        });
        // The last entry for a path counts: the first project by name comes last, and a project file's own project after all that hold it.
        ProjectIndex::new(held.chain(own))
    }

    /// Returns every project that the file at `path` belongs to, in the order of their names ignoring case. A project file belongs to its own project,
    /// whether that is loaded or not; any other file belongs to each project whose shared set of files holds it (DOCWELL-044, DOCWELL-046). The answer
    /// takes a look at every project's shared set of files at most, so it does not walk the tree.
    pub fn projects_of(&self, path: &Path) -> Vec<NodeId> {
        let file = normalize_lexically(path);
        self.projects_by_name
            .iter()
            .filter(|project| project.path == file || self.project_files.get(&project.node_id).is_some_and(|files| files.contains(&file)))
            .map(|project| project.node_id)
            .collect()
    }

    /// Returns the paths of the files below the node `node_id`, as the solution and its projects write them: those of a project, or of every project and
    /// solution folder for the root. Project and solution files are not among them, and a file that two projects hold comes twice. Nor are those that a project
    /// does not include and only shows (SETOOL-024). It walks the tree, so it is
    /// work for the background.
    pub fn files_below(&self, node_id: NodeId) -> impl Iterator<Item = &Path> {
        let mut waiting = vec![node_id];
        iter::from_fn(move || {
            let node = self.node(waiting.pop()?)?;
            waiting.extend(node.children());
            Some(node)
        })
        .filter(|node| matches!(node.kind(), NodeKind::File(_)) && !node.is_excluded())
        .filter_map(|node| node.path().map(PathBuf::as_path))
    }

    /// Records that the node `node_id` is the project `name`, whose file is at `path`.
    pub(crate) fn add_named_project(&mut self, node_id: NodeId, name: &str, path: &Path) {
        let project = NamedProject { lower_case_name: name.to_lowercase(), path: normalize_lexically(path), node_id };
        let index = self.projects_by_name.partition_point(|other| *other <= project);
        self.projects_by_name.insert(index, project);
    }

    /// Makes the files of the projects that are added from now on nest as `file_nesting` says.
    pub(crate) const fn set_file_nesting(&mut self, file_nesting: FileNestingChoice) {
        self.file_nesting = file_nesting;
    }

    /// Has the projects that are added from now on show what `shown_disk` says.
    pub(crate) fn set_shown_disk(&mut self, shown_disk: Arc<ShownDisk>) {
        self.shown_disk = shown_disk;
    }

    /// Records `files` as the files the solution file itself names.
    pub(crate) fn set_solution_files(&mut self, files: SharedFiles) {
        self.solution_files = files;
    }

    /// Records `files` as the files of the project whose node is `project_node`.
    pub(crate) fn set_project_files(&mut self, project_node: NodeId, files: SharedFiles) {
        self.project_files.insert(project_node, files);
    }

    /// Marks the node `node_id` as a file from outside the folder of its project (SETREE-043).
    pub(crate) fn mark_linked(&mut self, node_id: NodeId) {
        if let Some(node) = self.nodes.get_mut(node_id.get()) {
            node.mark_linked();
        }
    }

    /// Marks the node `node_id` as a file or folder that its project does not include (SETOOL-024).
    pub(crate) fn mark_excluded(&mut self, node_id: NodeId) {
        if let Some(node) = self.nodes.get_mut(node_id.get()) {
            node.mark_excluded();
        }
    }

    /// Notes that the folder of the node `node_id` holds something that was not read yet.
    pub(crate) fn mark_unread(&mut self, node_id: NodeId) {
        if let Some(node) = self.nodes.get_mut(node_id.get()) {
            node.mark_unread();
            self.unread_nodes.push(node_id);
        }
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
