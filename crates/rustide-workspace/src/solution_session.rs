//! The [`SolutionSession`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome};

use crate::{
    FileKind, NodeId, NodeKey, NodeKind, ProjectKind, SolutionEntry, SolutionFile, SolutionNode, SolutionTree,
    project_tree_builder::{add_project_contents, normalize_path, project_files},
    solution_tree::SharedFiles,
};

/// An open solution and what is known so far about each of its projects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionSession {
    /// The solution file.
    solution: SolutionFile,
    /// The state of each project, by the project file's path.
    project_states: HashMap<PathBuf, ProjectState>,
    /// The files the solution file itself names, for every tree to share.
    solution_files: SharedFiles,
    /// The files of each loaded project, by the project file's path, collected once when the project is evaluated.
    project_files: HashMap<PathBuf, SharedFiles>,
    /// The version the next tree gets. It grows with every change.
    version: u64,
}

/// What is known about one project of the open solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectState {
    /// The language host has not reported the project yet.
    Loading,
    /// The project was evaluated.
    Loaded(Box<EvaluatedProject>),
    /// The project could not be loaded.
    Failed {
        /// Why, in the words of the tool that failed.
        message: String,
    },
}

impl SolutionSession {
    /// Creates a session for `solution`, with every project loading.
    pub fn new(solution: SolutionFile) -> Self {
        let project_states = solution.project_paths().into_iter().map(|path| (path, ProjectState::Loading)).collect();
        let mut file_paths = vec![solution.path().to_path_buf()];
        SolutionEntry::collect_file_paths(solution.entries(), &mut file_paths);
        let solution_files = file_paths.iter().map(|path| normalize_path(path)).collect::<HashSet<_>>().into();
        Self { solution, project_states, solution_files, project_files: HashMap::new(), version: 1 }
    }

    /// Returns the solution file.
    pub const fn solution(&self) -> &SolutionFile {
        &self.solution
    }

    /// Returns the state of the project at `project_path`, or `None` when the solution has no such project.
    pub fn project_state(&self, project_path: &Path) -> Option<&ProjectState> {
        self.project_states.get(project_path)
    }

    /// Records what evaluating the project at `project_path` produced. Returns whether the solution has that project;
    /// an unknown project changes nothing.
    pub fn apply_project_outcome(&mut self, project_path: &Path, outcome: ProjectEvaluationOutcome) -> bool {
        let Some(state) = self.project_states.get_mut(project_path) else {
            return false;
        };
        *state = match outcome {
            ProjectEvaluationOutcome::Evaluated { project } => {
                self.project_files.insert(project_path.to_path_buf(), project_files(project_path, &project).into());
                ProjectState::Loaded(Box::new(project))
            }
            ProjectEvaluationOutcome::Failed { message } => {
                self.project_files.remove(project_path);
                ProjectState::Failed { message }
            }
        };
        self.version = self.version.saturating_add(1);
        true
    }

    /// Marks every project still loading as failed with `message`, for when the language host stops before reporting
    /// them.
    pub fn fail_loading_projects(&mut self, message: &str) {
        for state in self.project_states.values_mut().filter(|state| **state == ProjectState::Loading) {
            *state = ProjectState::Failed { message: message.to_owned() };
        }
        self.version = self.version.saturating_add(1);
    }

    /// Builds the tree the Solution Explorer shows for the session as it is now.
    pub fn build_tree(&self) -> SolutionTree {
        let total = self.project_states.len();
        let failed = self.project_states.values().filter(|state| matches!(state, ProjectState::Failed { .. })).count();
        let text = format!("Solution '{}' ({} of {total} projects)", self.solution.name(), total.saturating_sub(failed));
        let root_key = NodeKey::new(self.solution.path().to_string_lossy().into_owned());
        let mut tree =
            SolutionTree::with_root(SolutionNode::new(root_key.clone(), NodeKind::Solution, text, Some(self.solution.path().to_path_buf())), self.version);
        tree.set_solution_files(SharedFiles::clone(&self.solution_files));
        let root = tree.root();
        self.add_entries(&mut tree, root, &root_key, self.solution.entries());
        tree
    }

    /// Adds `entries` under `parent`: solution folders, then projects, then files, each group sorted by name ignoring
    /// case.
    fn add_entries(&self, tree: &mut SolutionTree, parent: NodeId, parent_key: &NodeKey, entries: &[SolutionEntry]) {
        let mut sorted: Vec<&SolutionEntry> = entries.iter().collect();
        sorted.sort_by_key(|entry| match entry {
            SolutionEntry::Folder { name, .. } => (0_u8, name.to_lowercase()),
            SolutionEntry::Project { name, .. } => (1, name.to_lowercase()),
            SolutionEntry::File { path } => (2, path.file_name().map_or_default(|name| name.to_string_lossy().to_lowercase())),
        });
        for entry in sorted {
            match entry {
                SolutionEntry::Folder { name, entries: folder_entries } => {
                    let key = parent_key.child(&format!("|folder|{name}"));
                    let node = tree.add_child(parent, key.clone(), NodeKind::SolutionFolder, name.clone(), None);
                    self.add_entries(tree, node, &key, folder_entries);
                }
                SolutionEntry::Project { name, path } => self.add_project(tree, parent, name, path),
                SolutionEntry::File { path } => {
                    let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
                    tree.add_child(parent, parent_key.child(&name), NodeKind::File(FileKind::of_path(path)), name, Some(path.clone()));
                }
            }
        }
    }

    /// Adds the project `name` at `path` under `parent`, with its contents once it is loaded.
    fn add_project(&self, tree: &mut SolutionTree, parent: NodeId, name: &str, path: &Path) {
        let key = NodeKey::new(format!("project|{}", path.to_string_lossy()));
        match self.project_states.get(path) {
            Some(ProjectState::Loaded(project)) => {
                let node = tree.add_child(
                    parent,
                    key.clone(),
                    NodeKind::Project(ProjectKind::of_project(path, Some(project))),
                    name.to_owned(),
                    Some(path.to_path_buf()),
                );
                add_project_contents(tree, node, &key, path, project);
                if let Some(files) = self.project_files.get(path) {
                    tree.set_project_files(node, SharedFiles::clone(files));
                }
            }
            Some(ProjectState::Failed { .. }) => {
                tree.add_child(parent, key, NodeKind::FailedProject, format!("{name} (failed to load)"), Some(path.to_path_buf()));
            }
            Some(ProjectState::Loading) | None => {
                tree.add_child(parent, key, NodeKind::Project(ProjectKind::of_project(path, None)), name.to_owned(), Some(path.to_path_buf()));
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_session.rs"]
mod tests;
