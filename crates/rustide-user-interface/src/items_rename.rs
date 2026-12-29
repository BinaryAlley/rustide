//! Giving a file or folder of the solution another name on the disk and everywhere in Rustide, all or nothing, without a step of Undo (FILEOP-001 to
//! FILEOP-005, FILEOP-078, FILEOP-083).

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Task};
use rustide_commands::CommandOrigin;
use rustide_workspace::{AgentChange, AgentWriting, RenamePlan};

use crate::{
    AgentConnections, AgentPermissions, CommandDispatcher, DocumentEntry, Evaluations, FileAccess, FileChangesError, FileRename, LanguageHost,
    OpenSolutionSaves, RENAME_AND_MOVE_FILES, SolutionService, UndoDirection,
    file_rename::{FollowedRename, PlacedRename, wait_until_opened},
    files_on_disk::FilesOnDisk,
    several_files_change::{hold_names, not_written, wait_for_unknown_documents, with_left},
};

/// How a rename ended.
type Outcome = Result<(), FileChangesError>;

/// The name of the folder in which Git keeps a repository, which an agent may not move.
const REPOSITORY_FOLDER: &str = ".git";

/// Gives the file or folder of `plan`, and what goes along with it, the new names on the disk. Open documents go along with their unsaved edits, and so do the
/// projects and everybody who follows [`crate::RenamedFiles`]. Nothing is ever replaced, and when one step cannot be done, the earlier ones are taken back.
/// A name that another program is in the way of is tried again for a second (FILEOP-181). It is no step of Undo (FILEOP-005).
///
/// An agent needs [`RENAME_AND_MOVE_FILES`], and all names have to be in its folders, wherever links lead. That is asked for whoever is behind what runs now.
/// Setting `stop` gives the rename up as long as not everything is renamed. It goes on when the task is dropped, so that nothing is left half done.
///
/// # Errors
///
/// The task returns why nothing was renamed, and which files could not get their old names back, if there are any.
pub fn rename_items(app: &mut App, plan: RenamePlan, stop: Arc<AtomicBool>) -> Task<Result<(), FileChangesError>> {
    let rename = ItemsRename { origin: CommandDispatcher::origin(app), plan: Arc::new(plan), stop };
    let (sender, outcome) = oneshot::channel();
    app.spawn(async move |task_app| {
        if sender.send(rename.run(task_app).await).is_err() {
            tracing::debug!("nobody waited for the outcome of a rename");
        }
    })
    .detach();
    app.spawn(async move |_| outcome.await.unwrap_or(Err(FileChangesError::GivenUp)))
}

/// A rename that is being made.
struct ItemsRename {
    /// Who wants it.
    origin: CommandOrigin,
    /// What gets another name.
    plan: Arc<RenamePlan>,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
}

/// The renames with where their names lead, and the paths of the files and of the folders without files that the projects have, before and after.
struct CheckedPlan {
    /// The renames.
    placed: Vec<PlacedRename>,
    /// The files.
    files: Arc<[PathBuf]>,
    /// The folders without files.
    folders: Arc<[PathBuf]>,
}

impl ItemsRename {
    /// Makes the rename.
    ///
    /// # Errors
    ///
    /// Returns why nothing was renamed.
    async fn run(&self, app: &mut AsyncApp) -> Outcome {
        let CheckedPlan { placed, files, folders } = self.check(app).await?;
        wait_for_unknown_documents(app).await;
        for rename in &placed {
            // Nobody can read the file while it is held.
            wait_until_opened(rename, app).await;
        }
        let (renames, _hold) = app.update(|hold_app| {
            let renames = placed.into_iter().map(|rename| FollowedRename::new(rename, hold_app)).collect::<Result<Vec<_>, _>>()?;
            FollowedRename::check_all(&renames, hold_app)?;
            let hold = hold_names(&renames, hold_app)?;
            Ok::<_, FileChangesError>((renames, hold))
        })?;
        for rename in &renames {
            rename.wait_for_save().await;
        }
        // That took time, in which the files, the links and what an agent may do can have changed.
        self.check(app).await?;
        let change = AgentChange::of_files(files.iter().cloned().chain(self.names()));
        let mut writing = app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin, |origin_app| Evaluations::note_writing(origin_app, change)));
        let outcome = self.rename(&renames, (&files, &folders), &mut writing, app).await;
        Evaluations::end_writing(writing, app).await;
        outcome
    }

    /// Checks everything that the disk knows: that whoever wants the rename may use all names, wherever these lead, and that each file and folder is there and
    /// can have its new name. Whether somebody may use them is asked before anything else, so that an agent hears nothing about others (FILEOP-210).
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn check(&self, app: &mut AsyncApp) -> Result<CheckedPlan, FileChangesError> {
        let access = app.update(|access_app| CommandDispatcher::run_for(access_app, self.origin, |origin_app| FileAccess::now(origin_app)));
        let plan = Arc::clone(&self.plan);
        let mut names = self.names();
        let checking = async move {
            let repositories = plan.renames().iter().filter(|_| plan.is_folder()).map(|(old, _)| old.join(REPOSITORY_FOLDER));
            names.extend(repositories.filter(|path| path.exists()));
            names.iter().try_for_each(|path| access.check_on_disk(path)).map_err(|refusal| FileChangesError::Refused { refusal })?;
            let create = if plan.is_folder() { FileRename::of_folder } else { FileRename::new };
            let placed = plan.renames().iter().map(|(old, new)| create(old.clone(), new.clone()).place()).collect::<Result<Vec<_>, _>>()?;
            PlacedRename::check_all(&placed.iter().collect::<Vec<_>>())?;
            Ok(CheckedPlan { placed, files: plan.file_paths().into(), folders: plan.folder_paths().into() })
        };
        app.background_spawn(checking).await
    }

    /// Returns the old and the new path of everything that is renamed on the disk.
    fn names(&self) -> Vec<PathBuf> {
        self.plan.renames().iter().flat_map(|(old, new)| [old.clone(), new.clone()]).collect()
    }

    /// Makes `renames`, which are held and noted as `writing`, on the disk, and then lets everybody follow them, among them the projects, which have `files`
    /// and `folders` from before and after.
    ///
    /// # Errors
    ///
    /// Returns why nothing was renamed.
    async fn rename(
        &self,
        renames: &[FollowedRename],
        (files, folders): (&Arc<[PathBuf]>, &Arc<[PathBuf]>),
        writing: &mut Option<AgentWriting>,
        app: &mut AsyncApp,
    ) -> Outcome {
        Evaluations::note_on_disk(writing, app).await.map_err(|refusal| FileChangesError::Refused { refusal })?;
        let (saves, _under_way, _documents) = app.update(|begin_app| {
            self.check_may_rename(begin_app)?;
            FollowedRename::check_all(renames, begin_app)?;
            // Rustide does not end in the middle of it.
            let under_way = DocumentEntry::saves(begin_app).begin();
            let (saves, documents) = CommandDispatcher::run_for(begin_app, self.origin, |origin_app| {
                let documents: Vec<_> = renames.iter().flat_map(|rename| rename.note_writing(origin_app)).collect();
                (OpenSolutionSaves::now(origin_app), documents)
            });
            Ok::<_, FileChangesError>((saves, under_way, documents))
        })?;
        let placed = renames.iter().map(|rename| rename.placed.clone()).collect();
        let is_given_up = Arc::clone(&self.stop);
        let on_disk = FilesOnDisk { files: Arc::default(), direction: UndoDirection::Redo, renames: placed, saves, is_given_up, is_patient: true };
        let executor = app.background_executor().clone();
        let mut outcome = on_disk.write(&executor).await.map_err(not_written);
        if outcome.is_ok()
            && let Err(cause) = app.update(|follow_app| self.follow(renames, (files, folders), follow_app))
        {
            outcome = Err(with_left(cause, on_disk.put_back(&executor).await));
        }
        // It is told in any case, since it can have read the files in between.
        let told = Arc::clone(files);
        let changed = app.background_spawn(async move { told.to_vec() }).await;
        app.update(|tell_app| LanguageHost::tell_of_changed_files(tell_app, changed));
        outcome
    }

    /// Checks that whoever wants the rename is still there and may make it.
    ///
    /// # Errors
    ///
    /// Returns that the connection of the agent has ended, or that its permission is off.
    fn check_may_rename(&self, app: &mut App) -> Outcome {
        if AgentConnections::has_ended(app, self.origin) {
            return Err(FileChangesError::GivenUp);
        }
        CommandDispatcher::run_for(app, self.origin, |origin_app| AgentPermissions::check_going_on(origin_app, &[&RENAME_AND_MOVE_FILES]))
            .map_err(|refusal| FileChangesError::Refused { refusal })
    }

    /// Lets everybody follow `renames`, which are made on the disk, unless a document of them has come, gone or got another name meanwhile. The projects follow
    /// all of them at once.
    ///
    /// # Errors
    ///
    /// Returns which document is in the way. Nobody has followed anything then.
    fn follow(&self, renames: &[FollowedRename], (files, folders): (&Arc<[PathBuf]>, &Arc<[PathBuf]>), app: &mut App) -> Outcome {
        FollowedRename::check_all(renames, app)?;
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            for rename in renames {
                rename.follow_with_documents(origin_app);
            }
            if let Some(solution) = SolutionService::main(origin_app) {
                solution.update(origin_app, |service, context| service.follow_files_and_folders(Arc::clone(files), Arc::clone(folders), context));
            }
        });
        Ok(())
    }
}
