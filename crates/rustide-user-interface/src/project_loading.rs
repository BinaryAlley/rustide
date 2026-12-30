//! Unloading projects and loading them again, with their documents (specs/solution-explorer/context-menus.md, SECTX-050, SECTX-051 and SECTX-056 to
//! SECTX-060).

use std::{collections::HashMap, path::PathBuf};

use gpui::{App, Entity};
use rustide_commands::CommandOrigin;
use rustide_workspace::{SolutionEntry, SolutionNode, SolutionTree};

use crate::{
    AgentPermissions, CommandDispatcher, DocumentEntry, FileAccess, OPEN_SOLUTIONS, QuestionItem, SolutionService, main_document_well,
    saving_before_closing::Leaving,
};

/// What happens to projects of the open solution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectLoading {
    /// They are unloaded, and their documents close (SECTX-056, SECTX-057).
    Unload,
    /// Those that are not loaded are loaded, and the documents of their project files close (SECTX-050).
    Load,
    /// As [`Self::Load`], and then so are the unloaded projects that they reference, and those that these reference (SECTX-051).
    LoadWithDependencies,
}

/// Projects of the open solution that are to be unloaded or loaded, once nothing would be lost by it.
#[derive(Debug, Clone)]
pub(crate) struct ChangedLoading {
    /// Where the solution is open.
    solution: Entity<SolutionService>,
    /// What [`SolutionService::closing_count`] was when somebody wanted it.
    closing_count: u64,
    /// The files of the projects.
    projects: Vec<PathBuf>,
    /// What happens to them.
    loading: ProjectLoading,
}

/// Does `loading` with `projects`, given as the paths of their files, when no document that closes with it has unsaved edits. Otherwise a person is asked
/// first whether they are saved (SECTX-057). An agent is refused (SECTX-060).
///
/// # Errors
///
/// Returns why nothing happened: a question is open, there is no document well, or an agent would lose unsaved edits or may not use one of the projects.
pub fn change_loaded_projects(solution: &Entity<SolutionService>, projects: Vec<PathBuf>, loading: ProjectLoading, app: &mut App) -> Result<(), String> {
    let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
    let changed = ChangedLoading { solution: solution.clone(), closing_count: solution.read(app).closing_count(), projects, loading };
    changed.check_projects(app)?;
    Leaving::of_projects(documents, changed, app).leave_or_ask(app)
}

impl ChangedLoading {
    /// Returns whether the solution is still the one whose projects these are.
    pub(crate) fn is_still_open(&self, app: &App) -> bool {
        self.solution.read(app).closing_count() == self.closing_count
    }

    /// Checks that whoever things happen for now may unload and load projects, and these (SECTX-060).
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not.
    pub(crate) fn check_may_go_on(&self, app: &App) -> Result<(), String> {
        self.check_projects(app)?;
        AgentPermissions::check_going_on(app, &[&OPEN_SOLUTIONS])
    }

    /// Checks that the projects are in the folders of the agent that things happen for now.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not use one of them.
    fn check_projects(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        self.projects.iter().try_for_each(|project| access.check(project, None))
    }

    /// Checks that nobody but a person is to be asked about the edits in `unsaved` (SECTX-060).
    ///
    /// # Errors
    ///
    /// Returns, for an agent, which documents it has to save first.
    pub(crate) fn check_unsaved(&self, unsaved: &[DocumentEntry], app: &App) -> Result<(), String> {
        if unsaved.is_empty() || !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Ok(());
        }
        let names: Vec<String> = unsaved.iter().map(|entry| entry.full_name(app)).collect();
        Err(format!("These documents would close and have unsaved changes: {}. Save them first.", names.join(", ")))
    }

    /// Returns whether `entry` closes with this. When a project is loaded, that is the document of its file alone. When it is unloaded, it is every document of
    /// its files, except one that a project which stays loaded has too.
    pub(crate) fn closes(&self, entry: &DocumentEntry, app: &App) -> bool {
        if self.loading != ProjectLoading::Unload {
            return self.projects.iter().any(|project| project == entry.path());
        }
        let solution = self.solution.read(app);
        let (Some(tree), Some(session)) = (solution.tree(), solution.session()) else { return false };
        let owners = owners_of(entry, &tree);
        let stays = |project: &PathBuf| !self.projects.contains(project) && !session.is_unloaded(project);
        !owners.is_empty() && owners.iter().any(|project| self.projects.contains(project)) && !owners.iter().any(stays)
    }

    /// Returns the list items of the question about `unsaved`: the documents below the names of the solution, the solution folders and the project (SECTX-057).
    pub(crate) fn items(&self, unsaved: &[DocumentEntry], app: &App) -> Vec<QuestionItem> {
        let mut by_project: HashMap<PathBuf, Vec<QuestionItem>> = HashMap::new();
        let mut others = Vec::new();
        let solution = self.solution.read(app);
        let tree = solution.tree();
        for (entry, item) in unsaved.iter().zip(QuestionItem::for_documents(unsaved, app)) {
            let owners = tree.as_ref().map(|shown| owners_of(entry, shown)).unwrap_or_default();
            match owners.into_iter().find(|project| self.projects.contains(project)) {
                Some(project) => by_project.entry(project).or_default().push(item),
                None => others.push(item),
            }
        }
        let mut items = Vec::new();
        if let Some(session) = solution.session() {
            items = below_headings(session.solution().entries(), &mut by_project);
            if !items.is_empty() {
                items.insert(0, QuestionItem::new(session.solution().name().to_owned()).bold());
            }
        }
        items.extend(others);
        items
    }

    /// Unloads or loads the projects, whose documents are closed.
    pub(crate) fn carry_out(&self, app: &mut App) {
        self.solution.update(app, |service, context| match self.loading {
            ProjectLoading::Unload => service.unload_projects(&self.projects, context),
            ProjectLoading::Load => service.load_projects(&self.projects, context),
            ProjectLoading::LoadWithDependencies => service.load_projects_with_dependencies(&self.projects, context),
        });
    }

    /// Returns what the title and the button of a question about it say.
    pub(crate) const fn labels(&self) -> (&'static str, &'static str) {
        match self.loading {
            ProjectLoading::Unload => ("Unload Project", "Unload"),
            ProjectLoading::Load | ProjectLoading::LoadWithDependencies => ("Reload Project", "Reload"),
        }
    }
}

/// Returns the files of the projects in `tree` that the document `entry` belongs to.
fn owners_of(entry: &DocumentEntry, tree: &SolutionTree) -> Vec<PathBuf> {
    let owners = tree.projects_of(entry.path());
    owners.into_iter().filter_map(|node_id| tree.node(node_id).and_then(SolutionNode::path).cloned()).collect()
}

/// Takes the items of the projects in `entries` out of `by_project` and returns them, in the order of the solution file, each project's below its name and
/// those of a solution folder below the folder's name. What has no items is left out.
fn below_headings(entries: &[SolutionEntry], by_project: &mut HashMap<PathBuf, Vec<QuestionItem>>) -> Vec<QuestionItem> {
    let mut items = Vec::new();
    for entry in entries {
        let (name, below) = match entry {
            SolutionEntry::Folder { name, entries: held } => (name, below_headings(held, by_project)),
            SolutionEntry::Project { name, path } => (name, by_project.remove(path).unwrap_or_default()),
            SolutionEntry::File { .. } => continue,
        };
        if !below.is_empty() {
            items.push(QuestionItem::new(name.clone()).bold());
            items.extend(below);
        }
    }
    items
}
