//! Deleting files and folders of the solution, one after the other, without a step of Undo (FILEOP-002, FILEOP-005, FILEOP-050 to FILEOP-056, FILEOP-143),
//! with the entries of the project files that name them (FILEOP-091, FILEOP-098).

use std::{
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Subscription, Task};
use rustide_commands::CommandOrigin;
use rustide_platform::{RecycleBin, RecycleBinError};
use rustide_workspace::{AgentChange, AgentWriting, EntryRemoval, FailureReason, ProjectFileChange};

use crate::{
    CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, DeletionError, DocumentEntry, Evaluations, FileAccess, FileChangesError, FileHold, FilesInChange,
    FoundEntry, FoundItem, ItemsToDelete, LanguageHost, OpenSolutionSaves, RecycleBinInUse, SolutionService, SystemEncoding, UndoDirection,
    changed_on_disk::follow_changed_files,
    document_editors::main_document_well,
    files_in_change::FileKey,
    files_on_disk::{FURTHER_TRY_COUNT, FileOnDisk, FilesOnDisk, TIME_BETWEEN_TRIES},
    items_rename::{check_saved, new_project_file, not_renamed},
    several_files_change::wait_for_unknown_documents,
    writing_start::WritingStart,
};

/// Why an item counts as not taken that the recycle bin says it has taken (FILEOP-053).
const STILL_THERE: &str = "it is still where it was";

/// What the person or agent who wants a deletion has agreed to in the question before it.
#[derive(Debug, Clone, Default)]
pub struct DeletionConsent {
    /// The files with unsaved edits that the question has named. Those of another file are in the way (FILEOP-051).
    pub unsaved: Vec<PathBuf>,
    /// Whether the question has said that nothing brings back what has no recycle bin (FILEOP-050).
    pub is_for_good: bool,
}

/// How a deletion ended that has begun.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeletionOutcome {
    /// How many of the chosen items are gone.
    pub deleted_count: usize,
    /// What could not be deleted, each with the reason, in the order in which it was tried. An item whose own files are gone can be here with a file that is
    /// tied to it.
    pub failed: Vec<(PathBuf, DeletionError)>,
    /// Whether it was stopped before everything was tried.
    pub is_stopped: bool,
}

/// Says to whoever waits how many of the chosen items were tried.
pub type DeletionProgress = Rc<dyn Fn(usize, &mut App)>;

/// Deletes what `items` has, one after the other: into the recycle bin that was handed in ([`RecycleBinInUse`]), or for good what that does not take, as far as
/// `consent` has it. The entries of the project files go before that, and those of what could not be deleted come back (FILEOP-098). Right before each file or
/// folder goes, it is looked at again, and it stays when it is not the same as in the question. A plan of links only takes their entries away (FILEOP-170). The
/// documents of what is gone are closed without a question (FILEOP-054). What another program uses is tried again for a second (FILEOP-181). `progress` hears
/// of each item that was tried.
///
/// An agent needs [`DELETE_FILES`], and [`DISCARD_UNSAVED_WORK`] for unsaved edits, and everything has to be in its folders, wherever links lead. That is asked
/// for whoever is behind what runs now. Setting `stop` ends it after the current item. It goes on when the task is dropped, so that nothing is left half done.
///
/// # Errors
///
/// The task returns why nothing was deleted. [`FileChangesError::Outdated`] says that a project file has changed since the plan was made: then a new plan can
/// go through.
pub fn delete_items(
    app: &mut App,
    items: ItemsToDelete,
    consent: DeletionConsent,
    (stop, progress): (Arc<AtomicBool>, DeletionProgress),
) -> Task<Result<DeletionOutcome, FileChangesError>> {
    let bin = RecycleBinInUse::of(app);
    let deletion = ItemsDeletion { origin: CommandDispatcher::origin(app), items: Arc::new(items), consent, bin, stop, progress };
    let (sender, outcome) = oneshot::channel();
    app.spawn(async move |task_app| {
        if sender.send(deletion.run(task_app).await).is_err() {
            tracing::debug!("nobody waited for the outcome of a deletion");
        }
    })
    .detach();
    app.spawn(async move |_| outcome.await.unwrap_or(Err(FileChangesError::GivenUp)))
}

/// A deletion that is being made.
struct ItemsDeletion {
    /// Who wants it.
    origin: CommandOrigin,
    /// What is deleted.
    items: Arc<ItemsToDelete>,
    /// What was agreed to.
    consent: DeletionConsent,
    /// Where it goes.
    bin: RecycleBin,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
    /// Who hears how far it is.
    progress: DeletionProgress,
}

/// What was done so far.
#[derive(Default)]
struct Deleted {
    /// How it ended.
    outcome: DeletionOutcome,
    /// The paths of which nothing is left.
    gone: Vec<PathBuf>,
}

impl ItemsDeletion {
    /// Makes the deletion.
    ///
    /// # Errors
    ///
    /// Returns why nothing was deleted.
    async fn run(&self, app: &mut AsyncApp) -> Result<DeletionOutcome, FileChangesError> {
        let held = self.check(self.items.plan().project_files().to_vec(), app).await?;
        wait_for_unknown_documents(app).await;
        let (documents, _hold) = app.update(|hold_app| {
            // Nobody can read or save the files while they are held.
            let kept = self.hold(&held, hold_app)?;
            Ok::<_, FileChangesError>((self.items.documents(hold_app), kept))
        })?;
        for document in &documents {
            document.save_ended().await;
        }
        // That took time, in which the files, the links and what an agent may do can have changed.
        let project_files = self.check(self.items.plan().project_files().to_vec(), app).await?;
        if let Some((_, project)) = held.iter().zip(&project_files).find(|(before, now)| before.file.key() != now.file.key()) {
            return Err(FileChangesError::Outdated { path: project.file.path().to_path_buf() });
        }
        let plan = self.items.plan();
        let changed = plan.file_paths().iter().map(PathBuf::as_path).chain(self.items.found().map(FoundItem::path));
        let changed: Vec<PathBuf> = changed.chain(plan.project_files().iter().map(ProjectFileChange::path)).map(Path::to_path_buf).collect();
        let change = AgentChange::of_files(changed.iter().cloned());
        let mut writing = app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin, |origin_app| Evaluations::note_writing(origin_app, change)));
        let outcome = self.delete(project_files, &mut writing, app).await;
        // It is told in any case, since it can have read the files in between.
        app.update(|tell_app| LanguageHost::tell_of_changed_files(tell_app, changed));
        Evaluations::end_writing(writing, app).await;
        outcome
    }

    /// Checks that whoever wants the deletion may use everything that it deletes and writes, wherever that leads, and that each of the project files `changes`
    /// has the text that was planned with and can be written (FILEOP-095). Returns these with their new texts.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn check(&self, changes: Vec<ProjectFileChange>, app: &mut AsyncApp) -> Result<Vec<FileOnDisk>, FileChangesError> {
        let access = app.update(|access_app| CommandDispatcher::run_for(access_app, self.origin, |origin_app| FileAccess::now(origin_app)));
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        let items = Arc::clone(&self.items);
        let checking = async move {
            let refused = |refusal| FileChangesError::Refused { refusal };
            items.found().try_for_each(|item| access.check_itself_on_disk(item.path())).map_err(refused)?;
            let folders_of_agent = access.with_followed_folders();
            let on_disk = |change: &ProjectFileChange| {
                let destination = folders_of_agent.follow_in_folders(change.path()).map_err(refused)?;
                new_project_file(change, destination, detection)
            };
            changes.iter().map(on_disk).collect()
        };
        app.background_spawn(checking).await
    }

    /// Holds `project_files` and everything that is deleted, so that nobody else in Rustide reads or changes them.
    ///
    /// # Errors
    ///
    /// Returns that somebody else has one of them.
    fn hold(&self, project_files: &[FileOnDisk], app: &mut App) -> Result<FileHold, FileChangesError> {
        let written = project_files.iter().map(|project| FileKey::clone(project.file.key())).collect();
        let deleted = self.items.found().map(|item| FileKey::clone(item.key())).collect();
        let mut paths = self.items.found().map(FoundItem::path).chain(project_files.iter().map(|project| project.file.path()));
        let path = paths.next().map_or_default(Path::to_path_buf);
        let busy = |_| FileChangesError::File { path, reason: "or something with it is being changed by something else in Rustide right now".to_owned() };
        FilesInChange::of(app).try_hold_with_renames(written, deleted).map_err(busy)
    }

    /// Takes the entries out of `project_files`, deletes the items, which are held and noted as `writing`, brings back the entries of what stayed, and lets the
    /// projects follow.
    ///
    /// # Errors
    ///
    /// Returns why nothing was deleted.
    async fn delete(
        &self,
        project_files: Vec<FileOnDisk>,
        writing: &mut Option<AgentWriting>,
        app: &mut AsyncApp,
    ) -> Result<DeletionOutcome, FileChangesError> {
        Evaluations::note_on_disk(writing, app).await.map_err(|refusal| FileChangesError::Refused { refusal })?;
        let ((start, _watching), _under_way) = app.update(|begin_app| {
            // More time can pass until the first project file is written (FILEOP-218).
            let watched = self.start(begin_app)?;
            check_saved(&project_files, begin_app)?;
            if let Some(path) = self.items.found().find_map(|item| self.unknown_edits(item, begin_app)) {
                return Err(FileChangesError::File { path, reason: "has unsaved edits by now".to_owned() });
            }
            // Rustide does not end in the middle of it.
            Ok((watched, DocumentEntry::saves(begin_app).begin()))
        })?;
        let executor = app.background_executor().clone();
        let stop = Arc::clone(&self.stop);
        app.update(|write_app| self.on_disk(project_files, (stop, start), write_app)).write(&executor).await.map_err(not_renamed)?;
        let mut deleted = self.delete_all(app).await;
        // What a project only links to stays, but its entry does not.
        let removal = EntryRemoval::new(deleted.gone.iter().chain(self.items.plan().links()).cloned());
        let not_corrected = self.correct_project_files(&removal, app).await;
        deleted.outcome.failed.extend(not_corrected);
        app.update(|follow_app| self.follow(&removal, follow_app));
        Ok(deleted.outcome)
    }

    /// Returns `project_files` as files that are written all or none, unless `start` is forbidden and until `stop` is set.
    fn on_disk(&self, project_files: Vec<FileOnDisk>, (stop, start): (Arc<AtomicBool>, WritingStart), app: &mut App) -> FilesOnDisk {
        FilesOnDisk {
            files: project_files.into(),
            direction: UndoDirection::Redo,
            renames: Arc::default(),
            saves: CommandDispatcher::run_for(app, self.origin, OpenSolutionSaves::now),
            is_given_up: stop,
            start,
            is_patient: true,
            are_names_in_texts: false,
        }
    }

    /// Deletes one item after the other until all were tried or it is stopped. Of an item the file itself goes first, and the files tied to it stay when it
    /// does.
    async fn delete_all(&self, app: &mut AsyncApp) -> Deleted {
        let mut deleted = Deleted::default();
        for (place, group) in self.items.groups().enumerate() {
            if self.stop.load(Ordering::Relaxed) {
                deleted.outcome.is_stopped = true;
                break;
            }
            let mut is_item_gone = true;
            for (position, item) in group.iter().enumerate() {
                match self.delete_one(item, !deleted.gone.is_empty(), app).await {
                    Ok(()) => deleted.gone.push(item.path().to_path_buf()),
                    Err(error) => {
                        deleted.gone.extend(self.missing_of(item, app).await);
                        deleted.outcome.failed.push((item.path().to_path_buf(), error));
                        if position == 0 {
                            is_item_gone = false;
                            break;
                        }
                    }
                }
            }
            deleted.outcome.deleted_count += usize::from(is_item_gone);
            app.update(|tell_app| (self.progress)(place + 1, tell_app));
        }
        deleted
    }

    /// Deletes what is at the path of `item`, unless it is not what the question was about, and closes its documents. What is gone already counts as deleted
    /// (FILEOP-182). Once something `has_begun` to go, a permission that is taken away ends nothing any more (MCPOPTIONS-041).
    ///
    /// # Errors
    ///
    /// Returns why it stayed.
    async fn delete_one(&self, item: &FoundItem, has_begun: bool, app: &mut AsyncApp) -> Result<(), DeletionError> {
        let mut outcome = self.try_to_delete(item, has_begun, app).await;
        for _ in 0..FURTHER_TRY_COUNT {
            if !matches!(outcome, Err(DeletionError::Failed { reason: FailureReason::InUse | FailureReason::InUseOrNoPermission })) {
                break;
            }
            app.background_executor().timer(TIME_BETWEEN_TRIES).await;
            outcome = self.try_to_delete(item, has_begun, app).await;
        }
        outcome?;
        app.update(|close_app| close_documents(item, close_app));
        Ok(())
    }

    /// Does once on a background thread what [`Self::delete_one`] does on the disk.
    ///
    /// # Errors
    ///
    /// Returns why it stayed.
    async fn try_to_delete(&self, item: &FoundItem, has_begun: bool, app: &mut AsyncApp) -> Result<(), DeletionError> {
        let (start, _watching) = app.update(|check_app| {
            let watched = if has_begun { Ok((WritingStart::default(), Vec::new())) } else { self.start(check_app) };
            let watched = watched.map_err(|_| DeletionError::NotAllowed)?;
            if self.unknown_edits(item, check_app).is_some() { Err(DeletionError::Unsaved) } else { Ok(watched) }
        })?;
        let (wanted, bin, is_for_good) = (item.clone(), self.bin.clone(), self.consent.is_for_good);
        // The current item is finished, so nothing ends the look at it.
        let deleting = async move { if start.try_begin() { delete_on_disk(&wanted, &bin, is_for_good) } else { Err(DeletionError::NotAllowed) } };
        app.background_spawn(deleting).await
    }

    /// Returns the files below `item`, which could not be deleted as a whole, of which nothing is left because it was deleted for good in part.
    async fn missing_of(&self, item: &FoundItem, app: &AsyncApp) -> Vec<PathBuf> {
        if item.has_bin() {
            return Vec::new();
        }
        let wanted = item.clone();
        let looking = async move {
            let is_gone = |path: &&Path| FoundEntry::all_at(path, &AtomicBool::new(true)).is_ok_and(|entries| entries.is_empty());
            wanted.files().map(FoundEntry::path).filter(is_gone).map(Path::to_path_buf).collect()
        };
        app.background_spawn(looking).await
    }

    /// Brings back the entries of what `removal` does not have, in one write for each project file. Returns the project files that could not be written.
    async fn correct_project_files(&self, removal: &EntryRemoval, app: &mut AsyncApp) -> Vec<(PathBuf, DeletionError)> {
        let changes = self.items.plan().project_files().iter();
        let corrected: Vec<_> = changes.filter_map(|change| change.corrected(removal).ok().flatten()).collect();
        if corrected.is_empty() {
            return Vec::new();
        }
        let lost: Vec<(PathBuf, DeletionError)> = corrected.iter().map(|change| (change.path().to_path_buf(), DeletionError::EntriesLost)).collect();
        let written = match self.check(corrected, app).await {
            Ok(files) => {
                let executor = app.background_executor().clone();
                // Nobody stops this, since the entries belong to files that are still there.
                app.update(|write_app| self.on_disk(files, (Arc::default(), WritingStart::default()), write_app)).write(&executor).await.map_err(not_renamed)
            }
            Err(error) => Err(error),
        };
        let Err(error) = written else { return Vec::new() };
        tracing::warn!(%error, "the entries of what could not be deleted could not be put back");
        lost
    }

    /// Returns the start of what is changed next, which is forbidden once whoever wants the deletion is gone or may not make it any more.
    ///
    /// # Errors
    ///
    /// Returns that the connection of the agent has ended, or that a permission is off.
    fn start(&self, app: &mut App) -> Result<(WritingStart, Vec<Subscription>), FileChangesError> {
        let needs = if self.consent.unsaved.is_empty() { vec![&DELETE_FILES] } else { vec![&DELETE_FILES, &DISCARD_UNSAVED_WORK] };
        WritingStart::with_needs(app, self.origin, needs)
    }

    /// Returns the path of a document of `item` with unsaved edits that the question has not named, if there is one.
    fn unknown_edits(&self, item: &FoundItem, app: &App) -> Option<PathBuf> {
        let unsaved = item.documents(app).into_iter().filter(|document| document.is_dirty(app));
        unsaved.map(|document| document.path().to_path_buf()).find(|path| !self.consent.unsaved.contains(path))
    }

    /// Lets the projects lose what `removal` has, and the tabs with project files show what is in these now (FILEOP-012, FILEOP-094).
    fn follow(&self, removal: &EntryRemoval, app: &mut App) {
        let plan = self.items.plan();
        let written: Vec<PathBuf> = plan.project_files().iter().map(|change| change.path().to_path_buf()).collect();
        let files: Arc<[PathBuf]> = plan.file_paths().iter().chain(&written).cloned().collect();
        let folders: Arc<[PathBuf]> = plan.folder_paths().iter().filter(|folder| removal.covers(folder)).cloned().collect();
        let without_entry: Arc<[_]> = written.iter().map(|project| (project.clone(), removal.clone())).collect();
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            if let Some(solution) = SolutionService::main(origin_app) {
                // The files of the plan are those of projects. What no project includes can be shown too (SETOOL-024).
                let deleted = self.items.found().map(|item| item.path().to_path_buf()).collect();
                solution.update(origin_app, |service, context| {
                    service.follow_removed_files(files, folders, without_entry, context);
                    service.follow_seen_files(deleted, context);
                });
            }
            if let Some(documents) = main_document_well(origin_app) {
                follow_changed_files(&documents, &written, origin_app);
            }
        });
    }
}

/// Deletes what is at the path of `item`: into `bin` when that takes it, or for good when it does not and `is_for_good` says that this was agreed to. This
/// belongs on a background thread.
///
/// # Errors
///
/// Returns why it stayed.
pub(crate) fn delete_on_disk(item: &FoundItem, bin: &RecycleBin, is_for_good: bool) -> Result<(), DeletionError> {
    let is_folder = item.is_folder();
    let failed = |error: &io::Error| {
        tracing::warn!(path = %item.path().display(), %error, "a file or folder could not be deleted");
        let told = FailureReason::of(error);
        // Windows says the same of a folder in which a program uses something (FILEOP-181).
        let reason = if is_folder && told == FailureReason::NoPermission { FailureReason::InUseOrNoPermission } else { told };
        DeletionError::Failed { reason }
    };
    // Another file, a link or a text of another program can be there since the question.
    let now = FoundEntry::all_at(item.path(), &AtomicBool::new(false)).map_err(|(_, error)| failed(&error))?;
    if now.is_empty() {
        return Ok(());
    }
    if now != item.entries() {
        return Err(DeletionError::Changed);
    }
    if item.has_bin() {
        let taken = bin.take(item.path()).map_err(|error| match error {
            RecycleBinError::Missing | RecycleBinError::TooLarge => DeletionError::NotTaken { reason: error.to_string() },
            RecycleBinError::Failed(cause) => {
                let problem = failed(&cause);
                if let DeletionError::Failed { reason: reason @ (FailureReason::Unknown | FailureReason::PathTooLong | FailureReason::NoSpace) } = &problem {
                    DeletionError::NotTaken { reason: reason.to_string() }
                } else {
                    problem
                }
            }
        });
        // The entry of a file goes from its project only when the file is really gone, whatever the bin says.
        return taken.and_then(|_| if is_there(item.path()) { Err(DeletionError::NotTaken { reason: STILL_THERE.to_owned() }) } else { Ok(()) });
    }
    if !is_for_good {
        return Err(DeletionError::NotTaken { reason: RecycleBinError::Missing.to_string() });
    }
    bin.delete_for_good(item.path()).map_err(|error| failed(&error))
}

/// Returns whether anything is at `path`, also a link that leads nowhere.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Closes the documents of `item`, which is gone, without a question, since the one before the deletion has said it (FILEOP-054).
pub(crate) fn close_documents(item: &FoundItem, app: &mut App) {
    let documents = item.documents(app);
    let Some(well) = main_document_well(app) else { return };
    for document in documents {
        let path = document.path().to_path_buf();
        if let Err(error) = well.update(app, |open, context| open.close(&path, context)) {
            tracing::debug!(path = %path.display(), %error, "the document of a deleted file has no tab");
        }
    }
}
