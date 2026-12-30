//! The [`LinkRemovalWork`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{AppContext as _, AsyncApp, Entity};
use rustide_commands::CommandOrigin;
use rustide_platform::is_same_path;
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, DeletionConsent, DeletionError, DeletionProgress, FileAccess, FileChangesError, ItemsToDelete, RecycleBinInUse,
    SolutionService, SystemEncoding, delete_items,
};
use rustide_workspace::DeletionPlan;

use crate::{
    deletion_work::MOST_FURTHER_PLANS,
    project_file_question::{ItemProblem, ProjectFileQuestion, unsaved_project_file},
    project_item::ProjectItem,
    reference_change::file_name,
};

/// The removal of linked files from the projects that link to them, one project after the other (FILEOP-170). Each project file is written once for all of its
/// links (FILEOP-143), and no file is deleted.
#[derive(Debug)]
pub(crate) struct LinkRemovalWork {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The project files, each with the files that it does not link to any more.
    projects: Vec<(PathBuf, Vec<PathBuf>)>,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
    /// Who wants it.
    origin: CommandOrigin,
}

impl LinkRemovalWork {
    /// Creates the removal of `links` from their projects in `solution`, which `origin` wants, until `stop` is set.
    pub(crate) fn new(solution: Entity<SolutionService>, links: Vec<ProjectItem>, stop: Arc<AtomicBool>, origin: CommandOrigin) -> Self {
        let mut projects: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
        for link in links {
            match projects.iter_mut().find(|(project, _)| is_same_path(project, &link.project_path)) {
                Some((_, known)) => known.push(link.path),
                None => projects.push((link.project_path, vec![link.path])),
            }
        }
        Self { solution, projects, stop, origin }
    }

    /// Returns the project files and the linked files.
    pub(crate) fn files(&self) -> Vec<PathBuf> {
        self.projects.iter().flat_map(|(project, links)| links.iter().chain([project])).cloned().collect()
    }

    /// Removes the links. Returns how many are gone, with what ended it before the last one, if something did.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> (usize, Result<(), ItemProblem>) {
        let mut origin = self.origin;
        let mut done = 0;
        for (project, links) in &self.projects {
            match self.remove(project, links, origin, app).await {
                Ok(answerer) => origin = answerer,
                Err(problem) => return (done, Err(problem)),
            }
            done += links.len();
        }
        (done, Ok(()))
    }

    /// Takes the entries of `links` out of the file of the project at `project` for `origin`. Returns who is behind the rest, which is whoever answered last.
    ///
    /// # Errors
    ///
    /// Returns why the project still links to them.
    async fn remove(&self, project: &Path, links: &[PathBuf], origin: CommandOrigin, app: &mut AsyncApp) -> Result<CommandOrigin, ItemProblem> {
        let question = ProjectFileQuestion { title: "Remove", paths: links.to_vec(), needs: &[&DELETE_FILES], stop: &self.stop };
        let mut origin = origin;
        let mut further_plan_count = 0;
        loop {
            let items = self.plan(project, links, origin, app).await?;
            if self.stop.load(Ordering::Relaxed) {
                return Err(ItemProblem::Stopped);
            }
            if let Some(document) = app.update(|find_app| unsaved_project_file(items.plan().project_files(), find_app)) {
                origin = question.save_first(document, origin, app).await?;
                continue;
            }
            // The links of one project go all at once, so there is no progress to tell of.
            let progress: DeletionProgress = Rc::new(|_, _| ());
            let ways = (Arc::clone(&self.stop), progress);
            let removing = app.update(|remove_app| {
                CommandDispatcher::run_for(remove_app, origin, |origin_app| delete_items(origin_app, items, DeletionConsent::default(), ways))
            });
            match removing.await {
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(ItemProblem::Stopped),
                Err(error) => return Err(problem_of(project, &error)),
                Ok(outcome) => {
                    let failed: Option<(PathBuf, DeletionError)> = outcome.failed.into_iter().next();
                    return failed.map_or(Ok(origin), |(path, error)| {
                        Err(ItemProblem::Refused { message: format!("{} could not be changed, because {error}.", file_name(&path)), file: Some(path) })
                    });
                }
            }
        }
    }

    /// Works out what changes in the file of the project at `project` as it is now, when it does not have `links` any more, and checks that `origin` may.
    ///
    /// # Errors
    ///
    /// Returns what is in the way, such as that the project gets the files by something else than entries of its own.
    async fn plan(&self, project: &Path, links: &[PathBuf], origin: CommandOrigin, app: &mut AsyncApp) -> Result<ItemsToDelete, ItemProblem> {
        let (known, detection, access, bin) = app.update(|read_app| {
            let session = self.solution.read(read_app).session().cloned();
            (session, SystemEncoding::detection(read_app), FileAccess::of(read_app, origin), RecycleBinInUse::of(read_app))
        });
        let session = known.ok_or(ItemProblem::Stopped)?;
        let (project_path, removed, stop) = (project.to_path_buf(), links.to_vec(), Arc::clone(&self.stop));
        let planning = async move {
            // Whoever may not use the project hears nothing of what its file says.
            access.check_on_disk(&project_path).map_err(ItemProblem::refused)?;
            let plan = DeletionPlan::of_links(&session, &project_path, removed, detection)
                .map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) })?;
            if plan.project_files().is_empty() {
                let message = format!("{} does not name it in an entry of its own, so it cannot be removed there.", file_name(&project_path));
                return Err(ItemProblem::Refused { message, file: Some(project_path) });
            }
            ItemsToDelete::look(plan, &access, &bin, &stop).map_err(|error| problem_of(&project_path, &error))
        };
        app.background_spawn(planning).await
    }
}

/// Returns `error`, for which the project file at `project` was not changed, as it is told (FILEOP-180).
fn problem_of(project: &Path, error: &FileChangesError) -> ItemProblem {
    let message =
        if let FileChangesError::Refused { refusal } = error { refusal.clone() } else { format!("{} could not be changed: {error}.", file_name(project)) };
    ItemProblem::of(error, message)
}
