//! The [`SolutionSession`] type.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_platform::{PathMap, PathSet, is_in_rustide_folder, is_same_path, normalize_lexically, path_after_rename};

use crate::{
    ChangedFiles, FileKind, FileNestingChoice, FolderListing, LoadedProject, NodeId, NodeKey, NodeKind, ProjectKind, ProjectRevision, ShownDisk, SolutionEntry,
    SolutionFile, SolutionNode, SolutionTree, is_build_file,
    name_order::NameOrder,
    project_entries::{EntriesProblem, ProjectEntries},
    project_tree_builder::add_project_contents,
    solution_tree::SharedFiles,
    tied_files::TiedFiles,
};

/// What the row below a project says that the user has unloaded (SETREE-042).
const UNLOADED_BY_USER: &str = "The project file is unloaded.";

/// An open solution and what is known so far about each of its projects.
///
/// A clone is a snapshot to build a tree from on another thread. It is cheap: clones share the solution file and every
/// evaluated project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionSession {
    /// The solution file.
    solution: Arc<SolutionFile>,
    /// The state of each project, by the project file's path.
    project_states: HashMap<Arc<Path>, ProjectState>,
    /// The files the solution file itself names, for every tree to share.
    solution_files: SharedFiles,
    /// How the files of the projects nest.
    file_nesting: FileNestingChoice,
    /// Which projects show all files of their folders, and what is known of those.
    shown_disk: Arc<ShownDisk>,
    /// The version the next tree gets. It grows with every change.
    version: u64,
}

/// What is known about one project of the open solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectState {
    /// The language host has not reported the project yet.
    Loading,
    /// The project was evaluated.
    Loaded(Arc<LoadedProject>),
    /// The project could not be loaded.
    Failed {
        /// Why, in the words of the tool that failed.
        message: String,
    },
    /// The project was evaluated before, and could not be any more after it had changed. It is shown as it was, but nothing that needs it as it is now can be
    /// done with it (OUTSIDE-072).
    Outdated {
        /// The project as it was evaluated last.
        project: Arc<LoadedProject>,
        /// Why it cannot be evaluated, in the words of the tool that failed.
        message: String,
    },
    /// The user has unloaded the project (SECTX-056). Nothing is known of it, and nothing is found out until it is loaded again.
    Unloaded,
}

impl ProjectState {
    /// Returns whether the project could not be loaded, or could not be read again.
    pub const fn has_failed(&self) -> bool {
        matches!(self, Self::Failed { .. } | Self::Outdated { .. })
    }

    /// Returns whether the project is neither loaded nor being loaded: it failed, or the user has unloaded it.
    pub const fn is_not_loaded(&self) -> bool {
        self.has_failed() || matches!(self, Self::Unloaded)
    }

    /// Returns the project as it was evaluated last, or `None` when it never was.
    pub const fn last_evaluated(&self) -> Option<&Arc<LoadedProject>> {
        match self {
            Self::Loaded(project) | Self::Outdated { project, .. } => Some(project),
            Self::Loading | Self::Failed { .. } | Self::Unloaded => None,
        }
    }
}

impl SolutionSession {
    /// Creates a session for `solution`, with every project loading and the nesting that a solution starts with.
    pub fn new(solution: SolutionFile) -> Self {
        let project_states = solution.project_paths().into_iter().map(|path| (path.into(), ProjectState::Loading)).collect();
        let solution_files = files_named_in(&solution);
        Self {
            solution: Arc::new(solution),
            project_states,
            solution_files,
            file_nesting: FileNestingChoice::default(),
            shown_disk: Arc::default(),
            version: 1,
        }
    }

    /// Puts `solution`, which the same file holds now, in the place of the solution file as it was. What is known of the projects that both have stays; the
    /// others are loading. Returns the paths of those, in the order of the solution file.
    pub fn replace_solution(&mut self, solution: SolutionFile) -> Vec<PathBuf> {
        let mut added = Vec::new();
        let mut project_states: HashMap<Arc<Path>, ProjectState> = HashMap::new();
        for path in solution.project_paths() {
            // A file that another program wrote can name a project twice.
            if project_states.contains_key(path.as_path()) {
                continue;
            }
            let state = self.project_states.remove(path.as_path()).unwrap_or_else(|| {
                added.push(path.clone());
                ProjectState::Loading
            });
            project_states.insert(path.into(), state);
        }
        self.project_states = project_states;
        self.solution_files = files_named_in(&solution);
        self.solution = Arc::new(solution);
        self.version = self.version.saturating_add(1);
        added
    }

    /// Returns the solution file.
    pub fn solution(&self) -> &SolutionFile {
        &self.solution
    }

    /// Returns the version of what is known now, which a tree built from it gets too. Every change gives a higher one.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Returns how the files of the projects nest.
    pub const fn file_nesting(&self) -> FileNestingChoice {
        self.file_nesting
    }

    /// Makes the files of the projects nest as `file_nesting` says, from the next tree on (SENEST-005).
    pub fn set_file_nesting(&mut self, file_nesting: FileNestingChoice) {
        if self.file_nesting != file_nesting {
            self.file_nesting = file_nesting;
            self.version = self.version.saturating_add(1);
        }
    }

    /// Returns which projects show all files of their folders, and what is known of those (SETOOL-024).
    pub const fn shown_disk(&self) -> &Arc<ShownDisk> {
        &self.shown_disk
    }

    /// Has the project at `project_path` show all files of its folder, from the next tree on (SETOOL-024). Returns whether that is new.
    pub fn show_all_files(&mut self, project_path: &Path) -> bool {
        let is_new = Arc::make_mut(&mut self.shown_disk).show_all(project_path);
        self.note_disk_change(is_new)
    }

    /// Has the project at `project_path` show only the files that it includes, from the next tree on (SETOOL-025). Returns whether that is new.
    pub fn show_own_files(&mut self, project_path: &Path) -> bool {
        let is_new = Arc::make_mut(&mut self.shown_disk).show_own(project_path);
        self.note_disk_change(is_new)
    }

    /// Takes in what the folders in `listed` hold, for the next tree. Returns whether that changes anything.
    pub fn set_folder_listings(&mut self, listed: Vec<(PathBuf, FolderListing)>) -> bool {
        let is_new = Arc::make_mut(&mut self.shown_disk).set_listings(listed);
        self.note_disk_change(is_new)
    }

    /// Gives the next tree another version when `is_changed`, which it returns.
    const fn note_disk_change(&mut self, is_changed: bool) -> bool {
        if is_changed {
            self.version = self.version.saturating_add(1);
        }
        is_changed
    }

    /// Returns the state of the project at `project_path`, or `None` when the solution has no such project.
    pub fn project_state(&self, project_path: &Path) -> Option<&ProjectState> {
        self.project_states.get(project_path)
    }

    /// Returns whether a project that is loaded is a test project. It takes a look at every project at most.
    pub fn has_test_project(&self) -> bool {
        self.project_states.values().any(|state| !state.has_failed() && state.last_evaluated().is_some_and(|project| project.is_test_project))
    }

    /// Returns whether a project could not be loaded; one that is still loading does not count. It takes a look at every project at most.
    pub fn has_failed_project(&self) -> bool {
        self.project_states.values().any(ProjectState::has_failed)
    }

    /// Returns whether the user has unloaded one of the projects.
    pub fn has_unloaded_project(&self) -> bool {
        self.project_states.values().any(|state| matches!(state, ProjectState::Unloaded))
    }

    /// Returns the files of the projects that the user has unloaded, in the order of the solution file.
    pub fn unloaded_projects(&self) -> Vec<PathBuf> {
        if !self.has_unloaded_project() {
            return Vec::new();
        }
        let mut projects = self.solution.project_paths();
        projects.retain(|path| self.is_unloaded(path));
        projects
    }

    /// Returns whether the user has unloaded the project at `project_path`.
    pub fn is_unloaded(&self, project_path: &Path) -> bool {
        matches!(self.project_state(project_path), Some(ProjectState::Unloaded))
    }

    /// Forgets what was read of the folders of the project at `project_path`, which nobody follows while it is unloaded. That it shows all files stays
    /// (SETOOL-027).
    fn forget_folders_of(&mut self, project_path: &Path) {
        if self.shown_disk.is_shown_for(project_path) {
            Arc::make_mut(&mut self.shown_disk).forget_folders_of(project_path);
        }
    }

    /// Unloads the project at `project_path` (SECTX-056). Returns what was known of it, or `None` when it is unloaded already or the solution has no such
    /// project, which changes nothing.
    pub fn unload(&mut self, project_path: &Path) -> Option<ProjectState> {
        let state = self.project_states.get_mut(project_path).filter(|state| **state != ProjectState::Unloaded)?;
        let known = mem::replace(state, ProjectState::Unloaded);
        self.forget_folders_of(project_path);
        self.version = self.version.saturating_add(1);
        Some(known)
    }

    /// Makes the project at `project_path` one that is still loading, when it is not loaded (SECTX-050). Returns whether it was not.
    pub fn begin_loading(&mut self, project_path: &Path) -> bool {
        let Some(state) = self.project_states.get_mut(project_path).filter(|state| state.is_not_loaded()) else { return false };
        *state = ProjectState::Loading;
        self.forget_folders_of(project_path);
        self.version = self.version.saturating_add(1);
        true
    }

    /// Records what evaluating the project at `project_path` produced. Returns whether the solution has that project, loaded or loading; an unknown one
    /// changes nothing, and neither does one that was unloaded meanwhile. The path may hold `.` and `..` segments, as a language host may write it: the
    /// project is known by where it is.
    pub fn apply_project_outcome(&mut self, project_path: &Path, outcome: ProjectEvaluationOutcome) -> bool {
        let project_path = normalize_lexically(project_path);
        let Some(state) = self.project_states.get_mut(project_path.as_path()).filter(|state| **state != ProjectState::Unloaded) else {
            return false;
        };
        *state = match outcome {
            ProjectEvaluationOutcome::Evaluated { project } => ProjectState::Loaded(Arc::new(LoadedProject::new(project_path, *project))),
            ProjectEvaluationOutcome::Failed { message } => ProjectState::Failed { message },
        };
        self.version = self.version.saturating_add(1);
        true
    }

    /// Records that the project at `project_path` was read again after it had changed, and cannot be evaluated because of `message`. What was known of it
    /// stays, and it counts as failed (OUTSIDE-072). An unknown project changes nothing, and neither does an unloaded one.
    pub fn mark_unreadable(&mut self, project_path: &Path, message: String) {
        let Some(state) = self.project_states.get_mut(project_path).filter(|state| **state != ProjectState::Unloaded) else { return };
        *state = match state.last_evaluated() {
            Some(project) => ProjectState::Outdated { project: Arc::clone(project), message },
            None => ProjectState::Failed { message },
        };
        self.version = self.version.saturating_add(1);
    }

    /// Records that `files` and the empty `folders`, all given as absolute paths, were just made on the disk, in every loaded project whose patterns take them,
    /// so that the next tree shows them before the project has been evaluated again (FILEOP-012). Returns the paths of the projects that changed. What no
    /// project takes or a project has already changes nothing.
    pub fn add_items(&mut self, files: &[PathBuf], folders: &[PathBuf]) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        for (path, state) in &mut self.project_states {
            if let ProjectState::Loaded(project) = state
                && let Some(with_items) = project.with_items(files, folders)
            {
                *project = Arc::new(with_items);
                changed.push(path.to_path_buf());
            }
        }
        if !changed.is_empty() {
            self.version = self.version.saturating_add(1);
        }
        changed
    }

    /// Records that the project at `project_path`, if it is loaded, references the projects `added` too and those of `removed` no more, so that the next tree
    /// shows it before the project has been evaluated again (REFS-006). Returns whether that changes anything.
    pub fn change_references(&mut self, project_path: &Path, added: &[PathBuf], removed: &[PathBuf]) -> bool {
        let Some(ProjectState::Loaded(project)) = self.project_states.get_mut(project_path) else { return false };
        let Some(changed) = project.with_references(added, removed) else { return false };
        *project = Arc::new(changed);
        self.version = self.version.saturating_add(1);
        true
    }

    /// Returns what `files`, which something else has made, changed or removed, change in the loaded projects, in the order of their paths (OUTSIDE-066). It
    /// takes time that grows with the files, so it belongs on a background thread, with a clone of the session.
    pub fn compare(&self, files: &ChangedFiles) -> Vec<ProjectRevision> {
        let revision = |(path, state): (&Arc<Path>, &ProjectState)| match state {
            ProjectState::Loaded(project) => ProjectRevision::of(path, project, files),
            ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded => None,
        };
        let mut revisions: Vec<ProjectRevision> = self.project_states.iter().filter_map(revision).collect();
        revisions.sort_unstable_by(|first, second| first.project_path().cmp(second.project_path()));
        revisions
    }

    /// Returns the projects that are made from one of `files`, in the order of their paths (OUTSIDE-070). When nobody knows what a project is made from,
    /// because it could not be read or is not read yet, every file counts that a build takes by its name, except those of the solution and of the other
    /// projects. An unloaded project is made from nothing until it is loaded again. It takes time that grows with the projects, so it belongs on a background
    /// thread, with a clone of the session.
    pub fn projects_made_from(&self, files: &ChangedFiles) -> Vec<PathBuf> {
        let changed: PathSet = files.paths().map(Path::to_path_buf).collect();
        let own: PathSet = self.project_states.keys().map(|path| path.to_path_buf()).chain([self.solution.path().to_path_buf()]).collect();
        let is_any_shared = files.paths().any(|path| is_build_file(path) && !own.contains(path));
        let is_made_from = |(path, state): &(&Arc<Path>, &ProjectState)| {
            let inputs = state.last_evaluated().and_then(|project| project.input_files.as_deref());
            let is_unknown = inputs.is_none() || state.has_failed();
            changed.contains(path)
                || (is_unknown && is_any_shared)
                || inputs.is_some_and(|input_files| input_files.iter().any(|input| changed.contains(Path::new(input))))
        };
        let known = self.project_states.iter().filter(|(_, state)| **state != ProjectState::Unloaded);
        let mut projects: Vec<PathBuf> = known.filter(is_made_from).map(|(path, _)| path.to_path_buf()).collect();
        projects.sort_unstable();
        projects
    }

    /// Returns whether a project has the file at `path` in an entry of its own, or in one of a file that it imports, so that another name of the file would
    /// have to be written there (FILEOP-091). A pattern that covers the file is no such entry. A project file that is there and cannot be read counts as naming
    /// the file. Of a project that was never evaluated only its own file is known. It reads the project files, so it belongs on a background thread, with a
    /// clone of the session.
    pub fn has_entry_for(&self, path: &Path) -> bool {
        self.file_with_entry_for(path).is_some()
    }

    /// Returns the file that has the entry of which [`Self::has_entry_for`] tells: a project file, or one that a project imports.
    fn file_with_entry_for(&self, path: &Path) -> Option<PathBuf> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let read = |file: &Path| ProjectEntries::read(file, &name);
        let names = |entries: &ProjectEntries, project_path: &Path| entries.name(project_path.parent().unwrap_or(project_path), path);
        self.file_that(read, names, |project| project.has_by_entry(path))
    }

    /// Returns the first project file, or file that a project imports, for which `names` says yes, given what `read` found in it and the path of the project;
    /// or the file of a project as it was evaluated for which `is_evaluated` does. One that is there and cannot be read counts too. Each file is read once.
    fn file_that<Content>(
        &self,
        read: impl Fn(&Path) -> Result<Content, EntriesProblem>,
        names: impl Fn(&Content, &Path) -> bool,
        is_evaluated: impl Fn(&LoadedProject) -> bool,
    ) -> Option<PathBuf> {
        // Every project of a solution can import the same files.
        let mut contents: PathMap<Result<Content, EntriesProblem>> = PathMap::default();
        let mut states: Vec<(&Path, &ProjectState)> = self.project_states.iter().map(|(path, state)| (path.as_ref(), state)).collect();
        states.sort_unstable_by_key(|(path, _)| *path);
        states.into_iter().find_map(|(project_path, state)| {
            let evaluated = state.last_evaluated();
            let imported = evaluated.and_then(|project| project.input_files.as_deref()).unwrap_or_default().iter().map(Path::new);
            let naming = [project_path].into_iter().chain(imported).find(|file| {
                if !contents.contains(file) {
                    contents.insert(file, read(file));
                }
                match contents.get(file) {
                    Some(Ok(content)) => names(content, project_path),
                    Some(Err(EntriesProblem::Unreadable)) => true,
                    // The conditions of a project look for files of every kind.
                    Some(Err(EntriesProblem::NotAProject)) => is_same_path(file, project_path),
                    None => false,
                }
            });
            naming.or_else(|| evaluated.is_some_and(|project| is_evaluated(project)).then_some(project_path)).map(Path::to_path_buf)
        })
    }

    /// Returns a file that would have to change in a way that Rustide cannot do yet when the file or folder at `path` got another name: the solution file, when
    /// it names that or something below it, or the file of a project that imports it (FILEOP-082).
    pub(crate) fn file_that_names(&self, path: &Path) -> Option<PathBuf> {
        let is_within = |file: &Path| path_after_rename(file, path, path).is_some();
        let mut in_solution = self.solution.project_paths();
        SolutionEntry::collect_file_paths(self.solution.entries(), &mut in_solution);
        in_solution.push(self.solution.path().to_path_buf());
        if in_solution.iter().any(|file| is_within(file)) {
            return Some(self.solution.path().to_path_buf());
        }
        let has_input = |project: &LoadedProject| project.input_files.iter().flatten().any(|input| is_within(Path::new(input)));
        let importing = self.project_states.iter().find(|(_, state)| state.last_evaluated().is_some_and(|project| has_input(project)));
        importing.map(|(project_path, _)| project_path.to_path_buf())
    }

    /// Returns the paths of the project files in their order, each with the project as it was evaluated last, if it ever was.
    pub(crate) fn projects_in_order(&self) -> Vec<(&Path, Option<&LoadedProject>)> {
        let mut projects: Vec<_> = self.project_states.iter().map(|(path, state)| (path.as_ref(), state.last_evaluated().map(Arc::as_ref))).collect();
        projects.sort_unstable_by_key(|(path, _)| *path);
        projects
    }

    /// Returns for each of `files` the file itself, followed by those in the same folder that a project ties to it, and to these in turn (FILEOP-125). A folder
    /// has none. This takes time that grows with the projects, so it belongs on a background thread, with a clone of the session.
    pub fn with_tied_files(&self, files: &[PathBuf]) -> Vec<Vec<PathBuf>> {
        let tied = TiedFiles::of(self);
        files.iter().map(|file| tied.with_tied(file, |path| path.parent() == file.parent())).collect()
    }

    /// Returns the projects as they were evaluated last, as far as they ever were.
    pub(crate) fn evaluated_projects(&self) -> impl Iterator<Item = &LoadedProject> {
        self.project_states.values().filter_map(ProjectState::last_evaluated).map(Arc::as_ref)
    }

    /// Returns whether the solution file is still the one that `earlier`, a clone of this session, has.
    pub fn has_solution_of(&self, earlier: &Self) -> bool {
        Arc::ptr_eq(&self.solution, &earlier.solution)
    }

    /// Takes over `revision`, so that the next tree shows it before the project has been evaluated again (FILEOP-012). Returns `false`, and changes nothing,
    /// when the project is not the one any more that was compared: then the files have to be compared once more.
    pub fn revise(&mut self, revision: &ProjectRevision) -> bool {
        let Some(ProjectState::Loaded(project)) = self.project_states.get_mut(revision.project_path()) else { return false };
        let Some(replacement) = revision.replacement_of(project) else { return false };
        *project = replacement;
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
        let missing = self.project_states.values().filter(|state| state.is_not_loaded()).count();
        let text = format!("Solution '{}' ({} of {total} projects)", self.solution.name(), total.saturating_sub(missing));
        let root_key = NodeKey::new(self.solution.path().to_string_lossy().into_owned());
        let mut tree =
            SolutionTree::with_root(SolutionNode::new(root_key.clone(), NodeKind::Solution, text, Some(self.solution.path().to_path_buf())), self.version);
        tree.set_solution_files(SharedFiles::clone(&self.solution_files));
        tree.set_file_nesting(self.file_nesting);
        tree.set_shown_disk(Arc::clone(&self.shown_disk));
        let root = tree.root();
        self.add_entries(&mut tree, root, &root_key, self.solution.entries());
        tree
    }

    /// Adds `entries` under `parent`: solution folders, then projects, then those that failed to load, then files, each group in the order of names
    /// (SETREE-027, SETREE-038). A project that could not be read again keeps its place (OUTSIDE-072), and so does one that the user has unloaded (SECTX-056).
    fn add_entries(&self, tree: &mut SolutionTree, parent: NodeId, parent_key: &NodeKey, entries: &[SolutionEntry]) {
        let mut sorted: Vec<&SolutionEntry> = entries.iter().collect();
        sorted.sort_by_cached_key(|entry| match entry {
            SolutionEntry::Folder { name, .. } => (0_u8, NameOrder::of(name)),
            SolutionEntry::Project { name, path } => {
                let has_failed = matches!(self.project_states.get(path.as_path()), Some(ProjectState::Failed { .. }));
                (if has_failed { 2 } else { 1 }, NameOrder::of(name))
            }
            SolutionEntry::File { path } => (3, NameOrder::of(&path.file_name().unwrap_or_default().to_string_lossy())),
        });
        for entry in sorted {
            match entry {
                SolutionEntry::Folder { name, entries: folder_entries } => {
                    let key = parent_key.child(&format!("|folder|{name}"));
                    let node = tree.add_child(parent, key.clone(), NodeKind::SolutionFolder, name.clone(), None);
                    self.add_entries(tree, node, &key, folder_entries);
                }
                SolutionEntry::Project { name, path } => self.add_project(tree, parent, name, path),
                // What Rustide itself keeps beside the solution is none of the user's files (SOLSTATE-002).
                SolutionEntry::File { path } if is_in_rustide_folder(path) => {}
                SolutionEntry::File { path } => {
                    let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
                    tree.add_child(parent, parent_key.child(&name), NodeKind::File(FileKind::of_path(path)), name, Some(path.clone()));
                }
            }
        }
    }

    /// Adds the project `name` at `path` under `parent`, with its contents once it is loaded, or the row that says that it is not (SETREE-042).
    fn add_project(&self, tree: &mut SolutionTree, parent: NodeId, name: &str, path: &Path) {
        let key = NodeKey::of_project(path);
        let node = match self.project_states.get(path) {
            Some(state @ (ProjectState::Loaded(project) | ProjectState::Outdated { project, .. })) => {
                let (kind, text) = if state.has_failed() {
                    (NodeKind::FailedProject, unloaded_text(name))
                } else {
                    (NodeKind::Project(ProjectKind::of_project(path, Some(project))), name.to_owned())
                };
                let node = tree.add_child(parent, key.clone(), kind, text, Some(path.to_path_buf()));
                // Adding items needs the paths on the user interface thread, where there is no time to collect them (FILEOP-194).
                project.items.collect_paths();
                add_project_contents(tree, node, &key, path, project.as_ref());
                tree.set_project_files(node, SharedFiles::clone(project.files()));
                node
            }
            Some(ProjectState::Failed { .. }) => {
                let text = unloaded_text(name);
                let node = tree.add_child(parent, key.clone(), NodeKind::FailedProject, text.clone(), Some(path.to_path_buf()));
                tree.add_child(node, key.child("|unloaded"), NodeKind::UnloadedProjectText, text, None);
                node
            }
            Some(ProjectState::Unloaded) => {
                let node = tree.add_child(parent, key.clone(), NodeKind::UnloadedProject, unloaded_text(name), Some(path.to_path_buf()));
                tree.add_child(node, key.child("|unloaded"), NodeKind::UnloadedProjectText, UNLOADED_BY_USER.to_owned(), None);
                node
            }
            Some(ProjectState::Loading) | None => {
                tree.add_child(parent, key, NodeKind::Project(ProjectKind::of_project(path, None)), name.to_owned(), Some(path.to_path_buf()))
            }
        };
        tree.add_named_project(node, name, path);
    }
}

/// Returns the text of the project `name` while it is not loaded (SETREE-042).
fn unloaded_text(name: &str) -> String {
    format!("{name} (unloaded)")
}

/// Returns the file of `solution` and the files that it names itself, except what Rustide keeps beside it.
fn files_named_in(solution: &SolutionFile) -> SharedFiles {
    let mut file_paths = vec![solution.path().to_path_buf()];
    SolutionEntry::collect_file_paths(solution.entries(), &mut file_paths);
    file_paths.retain(|path| !is_in_rustide_folder(path));
    file_paths.iter().map(|path| normalize_lexically(path)).collect::<HashSet<_>>().into()
}

#[cfg(test)]
#[path = "../tests/unit/solution_session.rs"]
mod tests;
