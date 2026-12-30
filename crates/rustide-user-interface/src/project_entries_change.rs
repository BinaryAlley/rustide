//! Writing new entries into project files, with nothing else changing on the disk, without a step of Undo (FILEOP-005, FILEOP-096).

use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Task};
use rustide_commands::CommandOrigin;
use rustide_workspace::{AgentChange, AgentWriting, ProjectFileChange, TransferPlan};

use crate::{
    AgentConnections, AgentPermissions, CommandDispatcher, DocumentEntry, Evaluations, FileAccess, FileChangesError, FileHold, FilesInChange, LanguageHost,
    OpenSolutionSaves, RENAME_AND_MOVE_FILES, SolutionService, SystemEncoding, UndoDirection,
    changed_on_disk::follow_changed_files,
    document_editors::main_document_well,
    files_in_change::FileKey,
    files_on_disk::{FileOnDisk, FilesOnDisk},
    items_rename::{check_saved, new_project_file, not_renamed},
    several_files_change::wait_for_unknown_documents,
};

/// Writes the project files of `plan`, all or none, and lets the projects follow. The plan is about the files and folders at `items`, which stay as they are.
/// A project file that has unsaved edits is in the way.
///
/// An agent needs [`RENAME_AND_MOVE_FILES`], and the project files and `items` have to be in its folders, wherever links lead. That is asked for whoever is
/// behind what runs now. Setting `stop` gives it up as long as nothing is written. It goes on when the task is dropped.
///
/// # Errors
///
/// The task returns why nothing was changed. [`FileChangesError::Outdated`] says that a project file has changed since the plan was made: then a new plan can
/// go through.
pub fn change_project_entries(app: &mut App, plan: TransferPlan, items: Vec<PathBuf>, stop: Arc<AtomicBool>) -> Task<Result<(), FileChangesError>> {
    let change = ProjectEntriesChange { origin: CommandDispatcher::origin(app), plan, items: items.into(), stop };
    let (sender, outcome) = oneshot::channel();
    app.spawn(async move |task_app| {
        if sender.send(change.run(task_app).await).is_err() {
            tracing::debug!("nobody waited for the outcome of a change of project files");
        }
    })
    .detach();
    app.spawn(async move |_| outcome.await.unwrap_or(Err(FileChangesError::GivenUp)))
}

/// A change of project files that is being made.
struct ProjectEntriesChange {
    /// Who wants it.
    origin: CommandOrigin,
    /// What is written, and what the projects follow.
    plan: TransferPlan,
    /// The files and folders that it is about.
    items: Arc<[PathBuf]>,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
}

impl ProjectEntriesChange {
    /// Makes the change.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed.
    async fn run(&self, app: &mut AsyncApp) -> Result<(), FileChangesError> {
        let held = self.check(app).await?;
        wait_for_unknown_documents(app).await;
        let _hold = app.update(|hold_app| Self::hold(&held, hold_app))?;
        // That took time, in which the files, the links and what an agent may do can have changed.
        let project_files = self.check(app).await?;
        if let Some((_, project)) = held.iter().zip(&project_files).find(|(before, now)| before.file.key() != now.file.key()) {
            return Err(FileChangesError::Outdated { path: project.file.path().to_path_buf() });
        }
        let written = self.written();
        let change = AgentChange::of_files(written.iter().cloned());
        let mut writing = app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin, |origin_app| Evaluations::note_writing(origin_app, change)));
        let outcome = self.write(project_files, &mut writing, app).await;
        // It is told in any case, since it can have read the files in between.
        app.update(|tell_app| LanguageHost::tell_of_changed_files(tell_app, written));
        Evaluations::end_writing(writing, app).await;
        outcome
    }

    /// Checks that whoever wants the change may use the items and the project files, wherever these lead, and that each project file has the text that was
    /// planned with and can be written (FILEOP-095). Returns these with their new texts.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn check(&self, app: &mut AsyncApp) -> Result<Vec<FileOnDisk>, FileChangesError> {
        let access = app.update(|access_app| CommandDispatcher::run_for(access_app, self.origin, |origin_app| FileAccess::now(origin_app)));
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        let (items, changes) = (Arc::clone(&self.items), self.plan.project_files().to_vec());
        let checking = async move {
            let refused = |refusal| FileChangesError::Refused { refusal };
            items.iter().try_for_each(|path| access.check_on_disk(path)).map_err(refused)?;
            let folders_of_agent = access.with_followed_folders();
            let on_disk = |change: &ProjectFileChange| {
                let destination = folders_of_agent.follow_in_folders(change.path()).map_err(refused)?;
                new_project_file(change, destination, detection)
            };
            changes.iter().map(on_disk).collect()
        };
        app.background_spawn(checking).await
    }

    /// Holds `project_files`, so that nobody else in Rustide reads or changes them.
    ///
    /// # Errors
    ///
    /// Returns that somebody else has one of them.
    fn hold(project_files: &[FileOnDisk], app: &mut App) -> Result<FileHold, FileChangesError> {
        let keys = project_files.iter().map(|project| FileKey::clone(project.file.key())).collect();
        let path = project_files.first().map(|project| project.file.path().to_path_buf()).unwrap_or_default();
        let busy = |_| FileChangesError::File { path, reason: "is being changed by something else in Rustide right now".to_owned() };
        FilesInChange::of(app).try_hold_with_renames(keys, Vec::new()).map_err(busy)
    }

    /// Returns the paths of the project files.
    fn written(&self) -> Vec<PathBuf> {
        self.plan.project_files().iter().map(ProjectFileChange::path).map(Path::to_path_buf).collect()
    }

    /// Writes `project_files`, which are held and noted as `writing`, and lets the projects follow.
    ///
    /// # Errors
    ///
    /// Returns why they are as they were.
    async fn write(&self, project_files: Vec<FileOnDisk>, writing: &mut Option<AgentWriting>, app: &mut AsyncApp) -> Result<(), FileChangesError> {
        Evaluations::note_on_disk(writing, app).await.map_err(|refusal| FileChangesError::Refused { refusal })?;
        let (saves, _under_way) = app.update(|begin_app| {
            self.check_may_go_on(begin_app)?;
            check_saved(&project_files, begin_app)?;
            let saves = CommandDispatcher::run_for(begin_app, self.origin, |origin_app| OpenSolutionSaves::now(origin_app));
            // Rustide does not end in the middle of it.
            Ok::<_, FileChangesError>((saves, DocumentEntry::saves(begin_app).begin()))
        })?;
        let on_disk = FilesOnDisk {
            files: project_files.into(),
            direction: UndoDirection::Redo,
            renames: Arc::default(),
            saves,
            is_given_up: Arc::clone(&self.stop),
            is_patient: true,
            are_names_in_texts: false,
        };
        let executor = app.background_executor().clone();
        on_disk.write(&executor).await.map_err(not_renamed)?;
        app.update(|follow_app| self.follow(follow_app));
        Ok(())
    }

    /// Checks that whoever wants the change is still there and may make it.
    ///
    /// # Errors
    ///
    /// Returns that the connection of the agent has ended, or that its permission is off.
    fn check_may_go_on(&self, app: &mut App) -> Result<(), FileChangesError> {
        if AgentConnections::has_ended(app, self.origin) {
            return Err(FileChangesError::GivenUp);
        }
        CommandDispatcher::run_for(app, self.origin, |origin_app| AgentPermissions::check_going_on(origin_app, &[&RENAME_AND_MOVE_FILES]))
            .map_err(|refusal| FileChangesError::Refused { refusal })
    }

    /// Lets the projects have what the plan says, and the tabs with project files show what is in these now (FILEOP-012, FILEOP-094).
    fn follow(&self, app: &mut App) {
        let written = self.written();
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            if let Some(solution) = SolutionService::main(origin_app) {
                let files: Arc<[PathBuf]> = written.clone().into();
                solution.update(origin_app, |service, context| service.follow_transfer((files, Arc::default()), Arc::default(), &self.plan, context));
            }
            if let Some(documents) = main_document_well(origin_app) {
                follow_changed_files(&documents, &written, origin_app);
            }
        });
    }
}
