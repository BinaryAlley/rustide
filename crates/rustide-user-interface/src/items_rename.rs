//! Giving a file or folder of the solution another name on the disk and everywhere in Rustide, all or nothing, without a step of Undo (FILEOP-001 to
//! FILEOP-005, FILEOP-078, FILEOP-083), with the entries of the project files that name it (FILEOP-090 to FILEOP-095).

use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Task};
use rustide_commands::CommandOrigin;
use rustide_platform::PathDestination;
use rustide_text::{ByteOffset, EncodingDetection, ReversibleEdits, TextEdit};
use rustide_workspace::{AgentChange, AgentWriting, KnownText, ProjectFileChange, RenamePlan, TextFileError};

use crate::{
    AgentConnections, AgentPermissions, ChangedFile, CommandDispatcher, DocumentEntry, Evaluations, FileAccess, FileChangesError, FileRename, LanguageHost,
    OpenSolutionSaves, RENAME_AND_MOVE_FILES, SolutionService, SystemEncoding, UndoDirection,
    changed_on_disk::follow_changed_files,
    closed_file::{check_new_text, read_closed_file},
    document_editors::{main_document_well, open_documents},
    file_rename::{FollowedRename, PlacedRename, wait_until_opened},
    files_in_change::file_key,
    files_on_disk::{DiskProblem, FileOnDisk, FilesOnDisk, UnchangedFiles},
    several_files_change::{hold_files, not_written, wait_for_unknown_documents, with_left},
    writing_start::WritingStart,
};

/// How a rename ended.
type Outcome = Result<(), FileChangesError>;

/// The name of the folder in which Git keeps a repository, which an agent may not move.
const REPOSITORY_FOLDER: &str = ".git";

/// Gives the file or folder of `plan`, and what goes along with it, the new names on the disk. Open documents go along with their unsaved edits, and so do the
/// projects and everybody who follows [`crate::RenamedFiles`]. Nothing is ever replaced, and when one step cannot be done, the earlier ones are taken back.
/// The project files of the plan get their new texts in the same steps (FILEOP-091); one that has unsaved edits is in the way.
/// A name that another program is in the way of is tried again for a second (FILEOP-181). It is no step of Undo (FILEOP-005).
///
/// An agent needs [`RENAME_AND_MOVE_FILES`], and all names and project files have to be in its folders, wherever links lead. That is asked for whoever is
/// behind what runs now. Setting `stop` gives the rename up as long as not everything is renamed. It goes on when the task is dropped, so that nothing is left
/// half done.
///
/// # Errors
///
/// The task returns why nothing was renamed, and which files could not get their old names back, if there are any. [`FileChangesError::Outdated`]
/// says that a project file has changed since the plan was made: then a new plan can go through.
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

/// The renames with where their names lead, what is written into project files, and what the projects follow.
struct CheckedPlan {
    /// The renames.
    placed: Vec<PlacedRename>,
    /// The project files with their new texts.
    project_files: Arc<[FileOnDisk]>,
    /// What the projects follow.
    followed: FollowedItems,
}

/// What of the projects gets another path. A folder can hold very many files, so this is collected in the background.
struct FollowedItems {
    /// The paths of the files from before and after, and those of the project files that change.
    files: Arc<[PathBuf]>,
    /// The paths of the folders without files from before and after.
    folders: Arc<[PathBuf]>,
    /// The files and these folders, each with the path from before and the one from after.
    moves: Arc<[(PathBuf, PathBuf)]>,
}

impl ItemsRename {
    /// Makes the rename.
    ///
    /// # Errors
    ///
    /// Returns why nothing was renamed.
    async fn run(&self, app: &mut AsyncApp) -> Outcome {
        let CheckedPlan { placed, project_files: held_files, followed } = self.check(app).await?;
        wait_for_unknown_documents(app).await;
        for rename in &placed {
            // Nobody can read the file while it is held.
            wait_until_opened(rename, app).await;
        }
        let (renames, _hold) = app.update(|hold_app| {
            let renames = placed.into_iter().map(|rename| FollowedRename::new(rename, hold_app)).collect::<Result<Vec<_>, _>>()?;
            FollowedRename::check_all(&renames, hold_app)?;
            let written: Vec<_> = held_files.iter().map(|project| (project.file.key(), project.file.path())).collect();
            let hold = hold_files(&written, &renames, hold_app)?;
            Ok::<_, FileChangesError>((renames, hold))
        })?;
        for rename in &renames {
            rename.wait_for_save().await;
        }
        // That took time, in which the files, the links and what an agent may do can have changed.
        let project_files = self.check(app).await?.project_files;
        if let Some((_, project)) = held_files.iter().zip(project_files.iter()).find(|(held, project)| held.file.key() != project.file.key()) {
            // A link leads elsewhere now, to a file that is not held.
            return Err(FileChangesError::Outdated { path: project.file.path().to_path_buf() });
        }
        let change = AgentChange::of_files(followed.files.iter().cloned().chain(self.names()));
        let mut writing = app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin, |origin_app| Evaluations::note_writing(origin_app, change)));
        let outcome = self.rename((&renames, &project_files), &followed, &mut writing, app).await;
        Evaluations::end_writing(writing, app).await;
        outcome
    }

    /// Checks everything that the disk knows: that whoever wants the rename may use all names, wherever these lead, and that each file and folder is there and
    /// can have its new name, and that each project file has the text that the plan was made for and can be written (FILEOP-095). Whether somebody may use them
    /// is asked before anything else, so that an agent hears nothing about others (FILEOP-210).
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn check(&self, app: &mut AsyncApp) -> Result<CheckedPlan, FileChangesError> {
        let access = app.update(|access_app| CommandDispatcher::run_for(access_app, self.origin, |origin_app| FileAccess::now(origin_app)));
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        let plan = Arc::clone(&self.plan);
        let mut names = self.names();
        let checking = async move {
            let repositories = plan.renames().iter().filter(|_| plan.is_folder()).map(|(old, _)| old.join(REPOSITORY_FOLDER));
            names.extend(repositories.filter(|path| path.exists()));
            names.iter().try_for_each(|path| access.check_on_disk(path)).map_err(|refusal| FileChangesError::Refused { refusal })?;
            let create = if plan.is_folder() { FileRename::of_folder } else { FileRename::new };
            let placed = plan.renames().iter().map(|(old, new)| create(old.clone(), new.clone()).place()).collect::<Result<Vec<_>, _>>()?;
            PlacedRename::check_all(&placed.iter().collect::<Vec<_>>())?;
            let folders_of_agent = access.with_followed_folders();
            let on_disk = |change: &ProjectFileChange| {
                let destination = folders_of_agent.follow_in_folders(change.path()).map_err(|refusal| FileChangesError::Refused { refusal })?;
                new_project_file(change, destination, detection)
            };
            let project_files = plan.project_files().iter().map(on_disk).collect::<Result<Vec<_>, _>>()?.into();
            let files = plan.file_paths().into_iter().chain(plan.project_files().iter().map(|change| change.path().to_path_buf())).collect();
            let followed = FollowedItems { files, folders: plan.folder_paths().into(), moves: plan.moves().into() };
            Ok(CheckedPlan { placed, project_files, followed })
        };
        app.background_spawn(checking).await
    }

    /// Returns the old and the new path of everything that is renamed on the disk, and the paths of the project files that change.
    fn names(&self) -> Vec<PathBuf> {
        let renamed = self.plan.renames().iter().flat_map(|(old, new)| [old.clone(), new.clone()]);
        renamed.chain(self.plan.project_files().iter().map(|change| change.path().to_path_buf())).collect()
    }

    /// Writes `project_files` and makes `renames`, which are held and noted as `writing`, on the disk, and then lets everybody follow them, among them the
    /// projects, which have the items `followed`.
    ///
    /// # Errors
    ///
    /// Returns why nothing was renamed.
    async fn rename(
        &self,
        (renames, project_files): (&[FollowedRename], &Arc<[FileOnDisk]>),
        followed: &FollowedItems,
        writing: &mut Option<AgentWriting>,
        app: &mut AsyncApp,
    ) -> Outcome {
        Evaluations::note_on_disk(writing, app).await.map_err(|refusal| FileChangesError::Refused { refusal })?;
        let (saves, _under_way, _documents) = app.update(|begin_app| {
            self.check_may_rename(begin_app)?;
            FollowedRename::check_all(renames, begin_app)?;
            check_saved(project_files, begin_app)?;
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
        let on_disk = FilesOnDisk {
            files: Arc::clone(project_files),
            direction: UndoDirection::Redo,
            renames: placed,
            saves,
            is_given_up,
            start: WritingStart::default(),
            is_patient: true,
            are_names_in_texts: true,
        };
        let executor = app.background_executor().clone();
        let mut outcome = on_disk.write(&executor).await.map_err(not_renamed);
        if outcome.is_ok()
            && let Err(cause) = app.update(|follow_app| self.follow(renames, followed, follow_app))
        {
            outcome = Err(with_left(cause, on_disk.put_back(&executor).await));
        }
        // It is told in any case, since it can have read the files in between.
        let told = Arc::clone(&followed.files);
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
    fn follow(&self, renames: &[FollowedRename], followed: &FollowedItems, app: &mut App) -> Outcome {
        FollowedRename::check_all(renames, app)?;
        let FollowedItems { files, folders, moves } = followed;
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            for rename in renames {
                rename.follow_with_documents(origin_app);
            }
            if let Some(solution) = SolutionService::main(origin_app) {
                let paths = (Arc::clone(files), Arc::clone(folders));
                solution.update(origin_app, |service, context| {
                    service.follow_renamed_files(paths, Arc::clone(moves), self.plan.project_files().into(), context);
                });
            }
            if let Some(documents) = main_document_well(origin_app) {
                // A tab with a project file shows what is in it now (FILEOP-094).
                let written: Vec<PathBuf> = self.plan.project_files().iter().map(|change| change.path().to_path_buf()).collect();
                follow_changed_files(&documents, &written, origin_app);
            }
        });
        Ok(())
    }
}

/// Reads the project file of `change`, which leads to `destination`, and returns what is written into it. This reads the disk, so it belongs on a background
/// thread.
///
/// # Errors
///
/// Returns that the file has changed since the change was worked out, or that it cannot be read or written, as far as that is known before.
pub(crate) fn new_project_file(change: &ProjectFileChange, destination: PathDestination, detection: EncodingDetection) -> Result<FileOnDisk, FileChangesError> {
    let in_the_way = |reason| FileChangesError::File { path: change.path().to_path_buf(), reason };
    let real_path = destination.path().unwrap_or_else(|| change.path());
    let file = read_closed_file(real_path, detection).map_err(in_the_way)?;
    if file.text != change.before() {
        return Err(FileChangesError::Outdated { path: change.path().to_path_buf() });
    }
    check_new_text(real_path, (change.after(), file.encoding), detection).map_err(in_the_way)?;
    let edit = TextEdit::new(ByteOffset::new(0)..ByteOffset::new(file.text.len()), change.after());
    let edits = ReversibleEdits::new(&file.text, vec![edit]).map_err(|error| in_the_way(format!("refused the change: {error}")))?;
    let texts = (KnownText::of(change.before()), KnownText::of(change.after()));
    let changed = ChangedFile::on_disk(change.path().to_path_buf(), destination, edits, texts);
    Ok(FileOnDisk { file: changed.clone(), changes: vec![changed] })
}

/// Checks that no open document has unsaved edits of one of `project_files`, by whatever path it was opened.
///
/// # Errors
///
/// Returns which file has some.
pub(crate) fn check_saved(project_files: &[FileOnDisk], app: &App) -> Outcome {
    if project_files.is_empty() {
        return Ok(());
    }
    let unsaved: Vec<_> = open_documents(app).into_iter().filter(|document| document.is_dirty(app)).collect();
    let key_of =
        |document: &DocumentEntry| document.destination(app).as_ref().and_then(PathDestination::path).map_or_else(|| file_key(document.path()), file_key);
    let keys: Vec<_> = unsaved.iter().map(key_of).collect();
    let in_the_way = project_files.iter().map(|project| &project.file).find(|file| keys.contains(file.key()));
    in_the_way.map_or(Ok(()), |file| Err(FileChangesError::File { path: Path::to_path_buf(file.path()), reason: "has unsaved edits".to_owned() }))
}

/// Returns the error that says why the files on disk were left as they were.
pub(crate) fn not_renamed(unchanged: UnchangedFiles) -> FileChangesError {
    match unchanged {
        UnchangedFiles { cause: Some(DiskProblem::Text(path, TextFileError::Changed { .. })), left } => with_left(FileChangesError::Outdated { path }, left),
        other => not_written(other),
    }
}
