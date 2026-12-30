//! The [`MembershipWork`] type.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{AppContext as _, AsyncApp, Entity};
use rustide_commands::CommandOrigin;
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, FileAccess, FileChangesError, RENAME_AND_MOVE_FILES, SolutionService, SystemEncoding, change_project_entries};
use rustide_workspace::TransferPlan;

use crate::{
    deletion_work::MOST_FURTHER_PLANS,
    project_file_question::{ItemProblem, ProjectFileQuestion, unsaved_project_file},
    project_item::ProjectItem,
    reference_change::file_name,
};

/// What happens to files and folders, which stay on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Membership {
    /// They are taken out of their projects (FILEOP-220).
    Excluded,
    /// They come into the projects in whose folders they are (FILEOP-221).
    Included,
}

/// Taking files and folders out of their projects, or into them, one project after the other. Each project file is written once for all of its items.
#[derive(Debug)]
pub(crate) struct MembershipWork {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// What happens.
    membership: Membership,
    /// The project files, each with its files and folders and whether each is a folder.
    projects: Vec<(PathBuf, Vec<(PathBuf, bool)>)>,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
    /// Who wants it.
    origin: CommandOrigin,
}

impl Membership {
    /// Returns the label of the command.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Excluded => "Exclude From Project",
            Self::Included => "Include In Project",
        }
    }

    /// Returns what has happened to something afterwards.
    pub(crate) const fn done(self) -> &'static str {
        match self {
            Self::Excluded => "excluded",
            Self::Included => "included",
        }
    }
}

impl MembershipWork {
    /// Creates the change of `items` in `solution`, which `origin` wants, until `stop` is set.
    pub(crate) fn new(
        solution: Entity<SolutionService>,
        membership: Membership,
        items: Vec<ProjectItem>,
        (stop, origin): (Arc<AtomicBool>, CommandOrigin),
    ) -> Self {
        let mut projects: Vec<(PathBuf, Vec<(PathBuf, bool)>)> = Vec::new();
        for item in items {
            let chosen = (item.path, item.is_folder);
            match projects.iter_mut().find(|(project, _)| is_same_path(project, &item.project_path)) {
                Some((_, known)) => known.push(chosen),
                None => projects.push((item.project_path, vec![chosen])),
            }
        }
        Self { solution, membership, projects, stop, origin }
    }

    /// Returns the project files, and the files and folders.
    pub(crate) fn files(&self) -> Vec<PathBuf> {
        self.projects.iter().flat_map(|(project, items)| items.iter().map(|(path, _)| path).chain([project])).cloned().collect()
    }

    /// Makes the change. Returns for how many items it is made, with what ended it before the last one, if something did.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> (usize, Result<(), ItemProblem>) {
        let mut origin = self.origin;
        let mut done = 0;
        for (project, items) in &self.projects {
            match self.change(project, items, origin, app).await {
                Ok(answerer) => origin = answerer,
                Err(problem) => return (done, Err(problem)),
            }
            done += items.len();
        }
        (done, Ok(()))
    }

    /// Changes the file of the project at `project` for `items`, as `origin` wants. Returns who is behind the rest, which is whoever answered last.
    ///
    /// # Errors
    ///
    /// Returns why it is as it was.
    async fn change(&self, project: &Path, items: &[(PathBuf, bool)], origin: CommandOrigin, app: &mut AsyncApp) -> Result<CommandOrigin, ItemProblem> {
        let paths: Vec<PathBuf> = items.iter().map(|(path, _)| path.clone()).collect();
        let question = ProjectFileQuestion { title: self.membership.label(), paths: paths.clone(), needs: &[&RENAME_AND_MOVE_FILES], stop: &self.stop };
        let mut origin = origin;
        let mut further_plan_count = 0;
        loop {
            let plan = self.plan(project, items, origin, app).await?;
            if self.stop.load(Ordering::Relaxed) {
                return Err(ItemProblem::Stopped);
            }
            if let Some(document) = app.update(|find_app| unsaved_project_file(plan.project_files(), find_app)) {
                origin = question.save_first(document, origin, app).await?;
                continue;
            }
            if self.membership == Membership::Excluded {
                app.update(|read_app| self.solution.update(read_app, |service, context| service.read_folders_above(project, &paths, context))).await;
            }
            let stop = Arc::clone(&self.stop);
            let changing = app.update(|change_app| {
                CommandDispatcher::run_for(change_app, origin, |origin_app| change_project_entries(origin_app, plan, paths.clone(), stop))
            });
            match changing.await {
                Ok(()) => return Ok(origin),
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(ItemProblem::Stopped),
                Err(error) => return Err(problem_of(project, &error)),
            }
        }
    }

    /// Works out what changes in the file of the project at `project` as it is now, and checks that `origin` may use it.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn plan(&self, project: &Path, items: &[(PathBuf, bool)], origin: CommandOrigin, app: &mut AsyncApp) -> Result<TransferPlan, ItemProblem> {
        let (known, detection, access) =
            app.update(|read_app| (self.solution.read(read_app).session().cloned(), SystemEncoding::detection(read_app), FileAccess::of(read_app, origin)));
        let session = known.ok_or(ItemProblem::Stopped)?;
        let (project_path, chosen, membership) = (project.to_path_buf(), items.to_vec(), self.membership);
        let planning = async move {
            // Whoever may not use the project hears nothing of what its file says.
            access.check_on_disk(&project_path).map_err(ItemProblem::refused)?;
            let planned = match membership {
                Membership::Excluded => TransferPlan::of_exclusion(&session, &project_path, &chosen, detection),
                Membership::Included => TransferPlan::of_inclusion(&session, &project_path, &chosen, detection),
            };
            let plan = planned.map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) })?;
            if plan.project_files().is_empty() {
                let message = format!("{} has no entry that would have to change for this.", file_name(&project_path));
                return Err(ItemProblem::Refused { message, file: Some(project_path) });
            }
            Ok(plan)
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
