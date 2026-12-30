//! Copying and moving files and folders into the projects of the solution, one after the other, without a step of Undo (FILEOP-002, FILEOP-005, FILEOP-035,
//! FILEOP-122 to FILEOP-127), with the entries of the project files (FILEOP-091).

use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::ErrorKind,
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
use rustide_platform::{PathSet, RecycleBin, path_after_rename, rename_without_replacing};
use rustide_workspace::{AgentChange, AgentWriting, FailureReason, ProjectFileChange, TransferPlan};

use crate::{
    CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, DocumentEntry, Evaluations, FileAccess, FileChangesError, FileHold, FilesInChange, FilesToTransfer,
    FoundEntry, FoundItem, LanguageHost, OpenSolutionSaves, RENAME_AND_MOVE_FILES, RecycleBinInUse, SolutionService, SystemEncoding, TransferError,
    TransferKind, UndoDirection,
    changed_on_disk::follow_changed_files,
    document_editors::{main_document_well, open_documents},
    file_rename::{FileRename, FollowedRename, PlacedRename},
    file_transfer::{FileTransfer, failed},
    files_in_change::FileKey,
    files_on_disk::{FURTHER_TRY_COUNT, FileOnDisk, FilesOnDisk, TIME_BETWEEN_TRIES},
    files_to_transfer::{TransferStep, steps_one_by_one, transfer_of},
    items_deletion::close_documents,
    items_rename::{check_saved, new_project_file, not_renamed},
    loading_from_disk::opened,
    several_files_change::wait_for_unknown_documents,
    writing_start::WritingStart,
};

/// How often the entries are worked out again when another program changes a project file in between, before Rustide gives up.
const MOST_FURTHER_PLANS: usize = 3;

/// What the person or agent who wants a transfer has agreed to in the question before it (FILEOP-122).
#[derive(Debug, Clone, Default)]
pub struct TransferConsent {
    /// Whether the files that are there may be replaced.
    pub replaces: bool,
    /// The files among them with unsaved edits that the question has named.
    pub unsaved: Vec<PathBuf>,
    /// Whether the question has said that nothing brings back what has no recycle bin.
    pub is_for_good: bool,
}

/// How a transfer ended that has begun.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransferOutcome {
    /// The chosen files and folders that came, by their new paths, also when something in one of the folders did not.
    pub arrived: Vec<PathBuf>,
    /// What did not come, or not as it should, each with the reason.
    pub failed: Vec<(PathBuf, TransferError)>,
    /// Whether it was stopped before everything was done.
    pub is_stopped: bool,
}

/// Says to whoever waits how many of how many steps are done.
pub type TransferProgress = Rc<dyn Fn(usize, usize, &mut App)>;

/// Copies and moves what `files` has, one after the other, and then writes the entries of what has come into the project files, all of them once. Right before
/// each file is touched it is looked at again, and it stays when it is not the same as before. What it replaces goes to the recycle bin that was handed in
/// ([`RecycleBinInUse`]) as far as `consent` has it, and its document is closed without a question. The documents of what moves go along with their unsaved
/// edits (FILEOP-125). An original on another drive goes only when the copy was compared with it. What another program uses is tried again for a second
/// (FILEOP-181). `progress` hears of each step.
///
/// An agent needs [`RENAME_AND_MOVE_FILES`] to move, [`DELETE_FILES`] to replace, and [`DISCARD_UNSAVED_WORK`] for unsaved edits, and everything has to be in
/// its folders, wherever links lead. That is asked for whoever is behind what runs now. Setting `stop` ends it after the current file. It goes on when the
/// task is dropped, so that nothing is left half done.
///
/// # Errors
///
/// The task returns why nothing was done.
pub fn transfer_items(
    app: &mut App,
    files: FilesToTransfer,
    consent: TransferConsent,
    (stop, progress): (Arc<AtomicBool>, TransferProgress),
) -> Task<Result<TransferOutcome, FileChangesError>> {
    let bin = RecycleBinInUse::of(app);
    let transfer = ItemsTransfer { origin: CommandDispatcher::origin(app), files: Arc::new(files), consent, bin, stop, progress };
    let (sender, outcome) = oneshot::channel();
    app.spawn(async move |task_app| {
        if sender.send(transfer.run(task_app).await).is_err() {
            tracing::debug!("nobody waited for the outcome of copying or moving files");
        }
    })
    .detach();
    app.spawn(async move |_| outcome.await.unwrap_or(Err(FileChangesError::GivenUp)))
}

/// A transfer that is being made.
struct ItemsTransfer {
    /// Who wants it.
    origin: CommandOrigin,
    /// What is copied and moved.
    files: Arc<FilesToTransfer>,
    /// What was agreed to.
    consent: TransferConsent,
    /// Where replaced files go.
    bin: RecycleBin,
    /// Whether nobody wants it any more.
    stop: Arc<AtomicBool>,
    /// Who hears how far it is.
    progress: TransferProgress,
}

/// What was done so far.
#[derive(Default)]
struct Transferred {
    /// The steps that were done.
    done: Vec<TransferStep>,
    /// The folders that are empty, the inner ones first.
    emptied: Vec<PathBuf>,
    /// What was not, each with the reason.
    failed: Vec<(PathBuf, TransferError)>,
    /// Whether it was stopped.
    is_stopped: bool,
}

impl Transferred {
    /// Returns whether something on the disk was changed. A file that only gets an entry was not.
    fn has_begun(&self) -> bool {
        self.done.iter().any(|step| !matches!(step, TransferStep::Include(_)))
    }
}

/// What the project files say now, and those that could not be written, each with the reason.
type EntriesWritten = (TransferPlan, Vec<(PathBuf, TransferError)>);

impl ItemsTransfer {
    /// Makes the transfer.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done.
    async fn run(&self, app: &mut AsyncApp) -> Result<TransferOutcome, FileChangesError> {
        let project_files = self.check(self.files.plan().project_files().to_vec(), app).await?;
        wait_for_unknown_documents(app).await;
        for document in app.update(|find_app| self.documents(find_app).into_iter().filter(|document| document.is_loading(find_app)).collect::<Vec<_>>()) {
            // Nobody can read the file while it is held.
            opened(&document, app).await;
        }
        let _hold = app.update(|hold_app| self.hold(&project_files, hold_app))?;
        for document in app.update(|find_app| self.documents(find_app)) {
            document.save_ended().await;
        }
        let paths = self.files.paths().into_iter().chain(self.files.plan().project_files().iter().map(|change| change.path().to_path_buf()));
        let change = AgentChange::of_files(paths);
        let mut writing = app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin, |origin_app| Evaluations::note_writing(origin_app, change)));
        let outcome = self.transfer(&project_files, &mut writing, app).await;
        // It is told in any case, since it can have read the files in between.
        let files = Arc::clone(&self.files);
        let told = app.background_spawn(async move { files.paths() }).await;
        app.update(|tell_app| LanguageHost::tell_of_changed_files(tell_app, told));
        Evaluations::end_writing(writing, app).await;
        outcome
    }

    /// Checks that whoever wants the transfer may use everything that it touches, wherever that leads, and that each of the project files `changes` has the
    /// text that was planned with and can be written (FILEOP-095). Returns these with their new texts.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn check(&self, changes: Vec<ProjectFileChange>, app: &mut AsyncApp) -> Result<Vec<FileOnDisk>, FileChangesError> {
        let access = app.update(|access_app| CommandDispatcher::run_for(access_app, self.origin, |origin_app| FileAccess::now(origin_app)));
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        let files = Arc::clone(&self.files);
        let checking = async move {
            let refused = |refusal| FileChangesError::Refused { refusal };
            let folders_of_agent = access.with_followed_folders();
            if !access.is_unrestricted() {
                files.paths().iter().try_for_each(|path| folders_of_agent.follow_in_folders(path).map(drop)).map_err(refused)?;
            }
            let on_disk = |change: &ProjectFileChange| {
                let destination = folders_of_agent.follow_in_folders(change.path()).map_err(refused)?;
                new_project_file(change, destination, detection)
            };
            changes.iter().map(on_disk).collect()
        };
        app.background_spawn(checking).await
    }

    /// Holds `project_files` and everything that is touched, so that nobody else in Rustide reads or changes it.
    ///
    /// # Errors
    ///
    /// Returns that somebody else has something of it.
    fn hold(&self, project_files: &[FileOnDisk], app: &mut App) -> Result<FileHold, FileChangesError> {
        let written = project_files.iter().map(|project| FileKey::clone(project.file.key())).collect();
        let path = self.files.items().first().map_or_else(|| self.files.wanted.project.clone(), |(from, _)| from.clone());
        let busy = |_| FileChangesError::File { path, reason: "or something with it is being changed by something else in Rustide right now".to_owned() };
        FilesInChange::of(app).try_hold_with_renames(written, self.files.keys().to_vec()).map_err(busy)
    }

    /// Returns the open documents of what is chosen or in its way, as far as their paths tell. One that was opened through a link is found when its turn comes.
    fn documents(&self, app: &App) -> Vec<DocumentEntry> {
        let is_concerned = |document: &DocumentEntry| {
            let is_below = |path: &PathBuf| path_after_rename(document.path(), path, path).is_some();
            self.files.items().iter().any(|(from, to)| is_below(from) || is_below(to))
        };
        open_documents(app).into_iter().filter(is_concerned).collect()
    }

    /// Goes through the steps, which are held and noted as `writing`, writes the entries, and lets the projects follow. `project_files` are those of the plan.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done.
    async fn transfer(
        &self,
        project_files: &[FileOnDisk],
        writing: &mut Option<AgentWriting>,
        app: &mut AsyncApp,
    ) -> Result<TransferOutcome, FileChangesError> {
        Evaluations::note_on_disk(writing, app).await.map_err(|refusal| FileChangesError::Refused { refusal })?;
        let _under_way = app.update(|begin_app| {
            self.start(begin_app)?;
            check_saved(project_files, begin_app)?;
            // Rustide does not end in the middle of it.
            Ok::<_, FileChangesError>(DocumentEntry::saves(begin_app).begin())
        })?;
        self.check_writable(project_files, app).await?;
        let mut transferred = self.go_through(app).await;
        self.remove_emptied(&mut transferred, app).await;
        let (plan, not_written) = self.write_entries(&transferred, app).await?;
        let Transferred { done, mut failed, is_stopped, .. } = transferred;
        failed.extend(not_written);
        app.update(|follow_app| self.follow(&done, &plan, follow_app));
        failed.splice(0..0, self.files.left().iter().cloned());
        let new_paths: PathSet = done.iter().map(TransferStep::new_path).flat_map(Path::ancestors).map(Path::to_path_buf).collect();
        let arrived = self.files.items().iter().map(|(_, to)| to).filter(|to| new_paths.contains(to)).cloned().collect();
        Ok(TransferOutcome { arrived, failed, is_stopped })
    }

    /// Checks that each of `project_files` can be written, so that nothing comes whose entries nobody can write (FILEOP-002). One that another program uses is
    /// tried again for a second (FILEOP-181).
    ///
    /// # Errors
    ///
    /// Returns which one cannot be written, and why.
    async fn check_writable(&self, project_files: &[FileOnDisk], app: &AsyncApp) -> Result<(), FileChangesError> {
        for path in project_files.iter().map(|project| project.file.path().to_path_buf()) {
            let mut further_try_count = 0;
            loop {
                let tried = path.clone();
                let opening = app.background_spawn(async move { OpenOptions::new().write(true).open(tried).map(drop) });
                let Err(error) = opening.await else { break };
                let reason = FailureReason::of(&error);
                if reason != FailureReason::InUse || further_try_count == FURTHER_TRY_COUNT {
                    return Err(FileChangesError::File { path, reason: format!("cannot be written, because {reason}") });
                }
                further_try_count += 1;
                app.background_executor().timer(TIME_BETWEEN_TRIES).await;
            }
        }
        Ok(())
    }

    /// Does one step after the other until all were tried or it is stopped.
    async fn go_through(&self, app: &mut AsyncApp) -> Transferred {
        let mut transferred = Transferred { emptied: self.files.emptied.clone(), ..Transferred::default() };
        let mut waiting: VecDeque<TransferStep> = self.files.steps.iter().cloned().collect();
        let (mut done_count, mut total) = (0_usize, waiting.len());
        while let Some(step) = waiting.pop_front() {
            if self.stop.load(Ordering::Relaxed) {
                transferred.is_stopped = true;
                break;
            }
            match self.do_step(&step, transferred.has_begun(), app).await {
                Err(StepProblem::NotAllowed) => {
                    transferred.is_stopped = true;
                    break;
                }
                Ok(()) => transferred.done.push(step),
                Err(StepProblem::OtherDrive) => {
                    let TransferStep::MoveFolder { entries, to } = &step else { continue };
                    // A folder cannot go to another drive as a whole, so its files go one by one.
                    let (steps, emptied) = steps_one_by_one(entries, to);
                    let links = entries.iter().filter(|entry| entry.is_link()).map(|entry| (entry.path().to_path_buf(), TransferError::Link));
                    transferred.failed.extend(links);
                    transferred.emptied.extend(emptied);
                    total = total.saturating_add(steps.len());
                    steps.into_iter().rev().for_each(|further| waiting.push_front(further));
                }
                Err(StepProblem::Failed(error)) => {
                    transferred.failed.push((step.original().to_path_buf(), error.clone()));
                    if error.has_arrived() {
                        transferred.done.extend(as_copy(step));
                    }
                }
            }
            done_count = done_count.saturating_add(1);
            app.update(|tell_app| (self.progress)(done_count, total, tell_app));
        }
        transferred
    }

    /// Does `step`, and lets the documents and everybody who knows files by their paths follow. Once something `has_begun` to come, a permission that is taken
    /// away ends nothing any more (MCPOPTIONS-041).
    ///
    /// # Errors
    ///
    /// Returns why it was not done.
    async fn do_step(&self, step: &TransferStep, has_begun: bool, app: &mut AsyncApp) -> Result<(), StepProblem> {
        if !has_begun {
            app.update(|check_app| self.start(check_app)).map_err(|_| StepProblem::NotAllowed)?;
        }
        let moving = step.clone();
        let placed = app.background_spawn(async move { rename_of(&moving) }).await;
        let rename = app.update(|prepare_app| {
            if let Some(replaced) = step.replaced() {
                self.check_can_replace(replaced, prepare_app)?;
            }
            placed.map(|rename| FollowedRename::new(rename, prepare_app).map_err(TransferError::from)).transpose()
        })?;
        if let Some(followed) = &rename {
            followed.wait_for_save().await;
        }
        let _documents = app.update(|note_app| {
            let noted = CommandDispatcher::run_for(note_app, self.origin, |origin_app| rename.as_ref().map(|followed| followed.note_writing(origin_app)));
            noted.unwrap_or_default()
        });
        let mut outcome = self.try_step(step, has_begun, app).await;
        for _ in 0..FURTHER_TRY_COUNT {
            if !matches!(&outcome, Err(StepProblem::Failed(error)) if error.is_in_use()) {
                break;
            }
            app.background_executor().timer(TIME_BETWEEN_TRIES).await;
            outcome = self.try_step(step, has_begun, app).await;
        }
        let has_arrived = matches!(&outcome, Err(StepProblem::Failed(error)) if error.has_arrived());
        if outcome.is_ok() || has_arrived {
            app.update(|follow_app| {
                CommandDispatcher::run_for(follow_app, self.origin, |origin_app| {
                    if let Some(replaced) = step.replaced() {
                        close_documents(replaced, origin_app);
                    }
                    if let Some(followed) = rename.filter(|_| !has_arrived) {
                        followed.follow_with_documents(origin_app);
                    }
                });
            });
        }
        outcome
    }

    /// Does once on a background thread what `step` does on the disk.
    ///
    /// # Errors
    ///
    /// Returns why it was not done.
    async fn try_step(&self, step: &TransferStep, has_begun: bool, app: &mut AsyncApp) -> Result<(), StepProblem> {
        // More time can pass until the step has its turn (FILEOP-218).
        let watched = app.update(|check_app| if has_begun { Ok((WritingStart::default(), Vec::new())) } else { self.start(check_app) });
        let (start, _watching) = watched.map_err(|_| StepProblem::NotAllowed)?;
        let (wanted, bin, is_for_good) = (step.clone(), self.bin.clone(), self.consent.is_for_good);
        // The current step is finished, so nothing ends it.
        let doing = async move {
            if !start.try_begin() {
                return Err(StepProblem::NotAllowed);
            }
            match &wanted {
                TransferStep::MakeFolder(path) => fs::create_dir_all(path).map_err(|error| StepProblem::Failed(failed(path, &error))),
                TransferStep::Include(_) => Ok(()),
                TransferStep::File(file) => file.make(&bin, is_for_good).map_err(StepProblem::Failed),
                TransferStep::MoveFolder { entries, to } => move_folder(entries, to),
            }
        };
        app.background_spawn(doing).await
    }

    /// Removes the folders from which everything has moved away. One in which something is left stays.
    async fn remove_emptied(&self, transferred: &mut Transferred, app: &AsyncApp) {
        if transferred.is_stopped {
            return;
        }
        let emptied = transferred.emptied.clone();
        let removing = async move {
            for folder in emptied {
                if let Err(error) = fs::remove_dir(&folder) {
                    tracing::debug!(path = %folder.display(), %error, "a folder stays, since something is left in it");
                }
            }
        };
        app.background_spawn(removing).await;
    }

    /// Writes the entries of what `transferred` has done into the project files, all of them once. Returns what they say now, and the project files that could
    /// not be written.
    ///
    /// # Errors
    ///
    /// Returns, when the entries are the first that is changed on the disk, that whoever wants the transfer is gone or may not make it any more.
    async fn write_entries(&self, transferred: &Transferred, app: &mut AsyncApp) -> Result<EntriesWritten, FileChangesError> {
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        for _ in 0..=MOST_FURTHER_PLANS {
            let (files, done) = (Arc::clone(&self.files), transferred.done.clone());
            let is_stopped = transferred.is_stopped;
            let planning = async move {
                let mut transfer = transfer_of(&files.wanted, done.iter());
                if is_stopped {
                    transfer.links.clear();
                }
                TransferPlan::new(&files.session, &transfer, detection)
            };
            let plan = match app.background_spawn(planning).await {
                Ok(plan) => plan,
                Err(error) => {
                    tracing::warn!(%error, "the entries of copied or moved files could not be worked out");
                    return Ok((TransferPlan::default(), vec![(error.path().to_path_buf(), TransferError::EntriesLost)]));
                }
            };
            if plan.project_files().is_empty() {
                return Ok((plan, Vec::new()));
            }
            let written = match self.check(plan.project_files().to_vec(), app).await {
                Ok(project_files) => self.write(project_files, transferred.has_begun(), app).await,
                Err(error) => Err(error),
            };
            match written {
                Ok(()) => return Ok((plan, Vec::new())),
                Err(FileChangesError::Outdated { .. }) => {}
                Err(error @ (FileChangesError::Refused { .. } | FileChangesError::GivenUp)) if !transferred.has_begun() => return Err(error),
                Err(error) => {
                    tracing::warn!(%error, "the entries of copied or moved files could not be written");
                    let lost = plan.project_files().iter().map(|change| (change.path().to_path_buf(), TransferError::EntriesLost)).collect();
                    return Ok((TransferPlan::default(), lost));
                }
            }
        }
        Ok((TransferPlan::default(), vec![(self.files.wanted.project.clone(), TransferError::EntriesLost)]))
    }

    /// Writes `project_files`, all or none. When files have come already, which `has_begun` says, nothing that is taken away stops it.
    ///
    /// # Errors
    ///
    /// Returns why they are as they were.
    async fn write(&self, project_files: Vec<FileOnDisk>, has_begun: bool, app: &mut AsyncApp) -> Result<(), FileChangesError> {
        let executor = app.background_executor().clone();
        let (on_disk, _watching) = app.update(|write_app| {
            let (start, watching) = if has_begun { (WritingStart::default(), Vec::new()) } else { self.start(write_app)? };
            check_saved(&project_files, write_app)?;
            let on_disk = FilesOnDisk {
                files: project_files.into(),
                direction: UndoDirection::Redo,
                renames: Arc::default(),
                saves: CommandDispatcher::run_for(write_app, self.origin, OpenSolutionSaves::now),
                // Nobody stops this, since the files have come already.
                is_given_up: Arc::default(),
                start,
                is_patient: true,
                are_names_in_texts: false,
            };
            Ok::<_, FileChangesError>((on_disk, watching))
        })?;
        on_disk.write(&executor).await.map_err(not_renamed)
    }

    /// Returns the start of what is changed next, which is forbidden once whoever wants the transfer is gone or may not make it any more.
    ///
    /// # Errors
    ///
    /// Returns that the connection of the agent has ended, or that a permission is off.
    fn start(&self, app: &mut App) -> Result<(WritingStart, Vec<Subscription>), FileChangesError> {
        let moves = self.files.wanted.items.iter().any(|(_, kind)| *kind == TransferKind::Move);
        let needs = [
            moves.then_some(&RENAME_AND_MOVE_FILES),
            (self.files.replaced().next().is_some()).then_some(&DELETE_FILES),
            (!self.consent.unsaved.is_empty()).then_some(&DISCARD_UNSAVED_WORK),
        ];
        WritingStart::with_needs(app, self.origin, needs.into_iter().flatten().collect())
    }

    /// Checks that it was agreed to that `replaced` goes, with the unsaved edits that it has.
    ///
    /// # Errors
    ///
    /// Returns that it was not.
    fn check_can_replace(&self, replaced: &FoundItem, app: &App) -> Result<(), TransferError> {
        if !self.consent.replaces {
            return Err(TransferError::AlreadyExists);
        }
        let mut unsaved = replaced.documents(app).into_iter().filter(|document| document.is_dirty(app));
        if unsaved.any(|document| !self.consent.unsaved.iter().any(|path| path == document.path())) { Err(TransferError::Unsaved) } else { Ok(()) }
    }

    /// Lets the projects follow the steps `done`, after which the project files are as `plan` says, and the tabs with project files show what is in these now
    /// (FILEOP-012, FILEOP-094).
    fn follow(&self, done: &[TransferStep], plan: &TransferPlan, app: &mut App) {
        let transfer = transfer_of(&self.files.wanted, done.iter());
        let written: Vec<PathBuf> = plan.project_files().iter().map(|change| change.path().to_path_buf()).collect();
        let moved = transfer.moved.iter().flat_map(|(old, new)| [old, new]);
        let files: Arc<[PathBuf]> = moved.chain(transfer.copied.iter().map(|(_, new)| new)).chain(&written).cloned().collect();
        let folders: Arc<[PathBuf]> = empty_folders(done, &files).chain(self.files.emptied.iter().cloned()).collect();

        let renames = transfer.moved.into();
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            if let Some(solution) = SolutionService::main(origin_app) {
                solution.update(origin_app, |service, context| service.follow_transfer((files, folders), renames, plan, context));
            }
            if let Some(documents) = main_document_well(origin_app) {
                follow_changed_files(&documents, &written, origin_app);
            }
        });
    }
}

/// Why a step was not done.
#[derive(Debug)]
enum StepProblem {
    /// The folder is on another drive than the place that it goes to.
    OtherDrive,
    /// Whoever wants the transfer is gone or may not make it any more, and nothing had begun.
    NotAllowed,
    /// It could not be.
    Failed(TransferError),
}

impl From<TransferError> for StepProblem {
    fn from(error: TransferError) -> Self {
        Self::Failed(error)
    }
}

/// Moves the folder that `entries` begin with to `to` as a whole, unless something in it is not the same any more. This belongs on a background thread.
///
/// # Errors
///
/// Returns why it stayed.
fn move_folder(entries: &[FoundEntry], to: &Path) -> Result<(), StepProblem> {
    let Some(from) = entries.first().map(FoundEntry::path) else { return Ok(()) };
    let now = FoundEntry::all_at(from, &AtomicBool::new(false)).map_err(|(path, error)| failed(&path, &error))?;
    if now != entries {
        return Err(TransferError::Changed.into());
    }
    rename_without_replacing(from, to).map_err(|error| {
        if error.kind() == ErrorKind::CrossesDevices {
            return StepProblem::OtherDrive;
        }
        // Windows says the same of a folder in which a program uses something (FILEOP-181).
        let problem = failed(from, &error);
        let is_in_use = matches!(problem, TransferError::Failed { reason: FailureReason::NoPermission });
        StepProblem::Failed(if is_in_use { TransferError::Failed { reason: FailureReason::InUseOrNoPermission } } else { problem })
    })
}

/// Returns the rename that lets everybody follow `step`, when it moves something. This reads the disk, so it belongs on a background thread.
fn rename_of(step: &TransferStep) -> Option<PlacedRename> {
    match step {
        TransferStep::File(FileTransfer { from, to, kind: TransferKind::Move, .. }) => {
            Some(FileRename::new(from.path().to_path_buf(), to.clone()).placed_elsewhere())
        }
        TransferStep::MoveFolder { entries, to } => Some(FileRename::of_folder(entries.first()?.path().to_path_buf(), to.clone()).placed_elsewhere()),
        TransferStep::File(FileTransfer { kind: TransferKind::Copy, .. }) | TransferStep::MakeFolder(_) | TransferStep::Include(_) => None,
    }
}

/// Returns `step` as one that has copied its file, because the original is still there.
fn as_copy(step: TransferStep) -> Option<TransferStep> {
    match step {
        TransferStep::File(file) => Some(TransferStep::File(FileTransfer { kind: TransferKind::Copy, ..file })),
        TransferStep::MakeFolder(_) | TransferStep::MoveFolder { .. } | TransferStep::Include(_) => None,
    }
}

/// Returns the folders without files that `done` has made or moved, with the paths that they had before.
fn empty_folders(done: &[TransferStep], files: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    let with_files: PathSet = files.iter().flat_map(|path| path.ancestors().skip(1)).map(Path::to_path_buf).collect();
    let folders = done.iter().flat_map(|step| match step {
        TransferStep::MakeFolder(path) => vec![path.clone()],
        TransferStep::MoveFolder { entries, to } => {
            let from = entries.first().map_or_else(PathBuf::new, |entry| entry.path().to_path_buf());
            let folders = entries.iter().filter(|entry| entry.is_folder()).map(FoundEntry::path);
            folders.flat_map(|path| [Some(path.to_path_buf()), path.strip_prefix(&from).ok().map(|rest| to.join(rest))]).flatten().collect()
        }
        TransferStep::File(_) | TransferStep::Include(_) => Vec::new(),
    });
    folders.filter(move |folder| !with_files.contains(folder)).collect::<Vec<_>>().into_iter()
}
