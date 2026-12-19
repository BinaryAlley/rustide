//! The [`GitService`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Subscription, Task, WeakEntity};
use rustide_commands::{Command, CommandError};
use rustide_platform::{FolderDepth, FolderWatch, FolderWatchEvents};
use rustide_user_interface::{
    BackgroundDrop, ClosedFolder, ClosedFolders, CommandDispatcher, DocumentWell, GIT_FOLDER_REFUSAL, SolutionService, StatePart, StateRegistry,
    drop_in_background,
};

use crate::{GitServiceOptions, RepositoryReader, RepositoryReading, git_commands::REFRESH, repository_state::RepositoryState};

/// How long nothing has to change before the repository is read again (GITBASE-013).
const PAUSE: Duration = Duration::from_millis(500);

/// How long changes that keep coming can put off reading.
const LONGEST_PAUSE: Duration = Duration::from_secs(2);

/// The one reader of the open solution's repository for the whole of Rustide (GITBASE-010). Everything that shows something about the repository observes it.
///
/// It reads when a solution is opened, when it is told to, and after changes on disk, after saving a document and when Rustide's window becomes active, but
/// never two times at once and not too often (GITBASE-013). Reading, comparing and counting happen away from the user interface thread, which only takes over
/// the finished state. The folders with the repository's own data are closed to AI agents as soon as they were read (GITBASE-098).
#[derive(Debug)]
pub struct GitService {
    /// What reads the repository.
    reader: Arc<dyn RepositoryReader>,
    /// The folder of the open solution.
    folder: Option<PathBuf>,
    /// What is known about the repository.
    state: Arc<RepositoryState>,
    /// The number of the state, which grows when the state changes (GITBASE-094).
    state_number: u64,
    /// The read that runs. Dropping it ends the read.
    read: Option<Task<()>>,
    /// Whether the user asked for another read while one was running.
    is_refresh_wanted: bool,
    /// The changes since the last read was started.
    changes: Option<Changes>,
    /// The wait until the changes are read.
    pause: Option<Task<()>>,
    /// The end of the last read and how long it took.
    last_read: Option<(Instant, Duration)>,
    /// The paths of the open documents with unsaved changes.
    unsaved_documents: Vec<PathBuf>,
    /// Takes the folders that have to be followed, each time all of them.
    followed_folders: Sender<Vec<PathBuf>>,
    /// Waits for changes in the followed folders.
    _following: Task<()>,
    /// The subscriptions to the solution and the documents, and to the end of Rustide.
    _subscriptions: Vec<Subscription>,
}

/// When something changed that was not read yet.
#[derive(Debug, Clone, Copy)]
struct Changes {
    /// The time of the first change.
    first: Instant,
    /// The time of the last one.
    last: Instant,
}

impl GitService {
    /// Creates the service for the repository of `solution`, which reads again when one of `documents` is saved, and registers its command and states.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when there is a service already.
    pub fn create(
        options: GitServiceOptions,
        solution: &Entity<SolutionService>,
        documents: &Entity<DocumentWell>,
        app: &mut App,
    ) -> Result<Entity<Self>, CommandError> {
        let GitServiceOptions { reader, folder_watch } = options;
        let service = app.new(|context: &mut Context<'_, Self>| {
            let (followed_folders, wanted_folders) = async_channel::unbounded();
            let subscriptions = vec![
                context.observe(solution, |this, changed_solution, context| this.follow_solution(&changed_solution, context)),
                context.observe(documents, |this, changed_documents, context| this.follow_documents(&changed_documents, context)),
                // Nobody waits for a read when Rustide exits (GITBASE-095).
                context.on_app_quit(|this, _| {
                    this.read = None;
                    async {}
                }),
            ];
            Self {
                reader,
                folder: None,
                state: Arc::new(RepositoryState::NoSolution),
                state_number: 0,
                read: None,
                is_refresh_wanted: false,
                changes: None,
                pause: None,
                last_read: None,
                unsaved_documents: Vec::new(),
                followed_folders,
                _following: context.spawn(async move |service, task_context| follow_changes(service, folder_watch, wanted_folders, task_context).await),
                _subscriptions: subscriptions,
            }
        });
        let refreshed = service.downgrade();
        let refresh = Rc::new(move |_: &_, handler_app: &mut App| refreshed.update(handler_app, Self::refresh).unwrap_or_else(|error| Err(error.to_string())));
        CommandDispatcher::register(app, Command::new(REFRESH, "Refresh"), Some(refresh))?;
        Self::register_states(&service, app);
        service.update(app, |this, context| this.follow_solution(solution, context));
        Ok(service)
    }

    /// Returns whether a read is running.
    pub const fn is_reading(&self) -> bool {
        self.read.is_some()
    }

    /// Reads the repository again soon, because Rustide's window became active: the user may have done something elsewhere, such as installing Git
    /// (GITBASE-005, GITBASE-011).
    pub fn window_activated(&mut self, context: &mut Context<'_, Self>) {
        if self.folder.is_some() {
            self.note_change(context);
        }
    }

    /// Registers the states. They do not keep `service` alive.
    fn register_states(service: &Entity<Self>, app: &mut App) {
        let shown = service.downgrade();
        let reader = Rc::new(move |reader_app: &App| {
            shown.upgrade().map(|upgraded| upgraded.read(reader_app)).map_or_default(|this| this.state.to_repository_json(this.state_number, this.is_reading()))
        });
        let repository = StateRegistry::register(
            app,
            "git.repository",
            "The Git repository of the open solution: whether it can be used, its branch, the commits that only one side has, the operation in progress and the numbers of changed files.",
            reader,
        );
        let listed = service.downgrade();
        let files_reader = Rc::new(move |reader_app: &App, part: StatePart| {
            listed.upgrade().map(|upgraded| upgraded.read(reader_app)).map_or_default(|this| this.state.to_files_json(this.state_number, part))
        });
        let files = StateRegistry::register_long(
            app,
            "git.changed-files",
            "The changed files of the Git repository, sorted by path: those from firstFile on out of fileCount, each with its section, the letter for what happened to it, the old path of a rename and the kind of a conflict. Parts with the same stateNumber belong together.",
            files_reader,
        );
        for id in [repository, files].into_iter().filter_map(Result::err) {
            tracing::warn!(id, "a state of Git is already registered");
        }
    }

    /// Reads the repository at once, or as soon as the read that runs has ended (GITBASE-014).
    fn refresh(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.folder.is_none() {
            return Err("There is no repository to read while no solution is open.".to_owned());
        }
        if self.is_reading() {
            self.is_refresh_wanted = true;
        } else {
            self.start_read(context);
        }
        Ok(())
    }

    /// Reads the repository of `solution` when that is another one than before.
    fn follow_solution(&mut self, solution: &Entity<SolutionService>, context: &mut Context<'_, Self>) {
        let folder = solution.read(context).session().map(|session| session.solution().folder());
        if folder == self.folder.as_deref() {
            return;
        }
        self.folder = folder.map(Path::to_owned);
        self.read = None;
        self.is_refresh_wanted = false;
        self.changes = None;
        self.pause = None;
        self.last_read = None;
        // Until the first read says what else has to be followed, changes near the solution are not missed.
        self.follow_folders(self.folder.iter().cloned().collect());
        self.show(if self.folder.is_some() { RepositoryState::Reading } else { RepositoryState::NoSolution }, context);
        self.start_read(context);
        context.notify();
    }

    /// Notes a change when one of `documents` was saved, so that it shows also where the operating system does not report it. Typing is no change on disk
    /// (GITBASE-012).
    fn follow_documents(&mut self, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) {
        let well = documents.read(context);
        let entries = well.documents();
        let unsaved = || entries.iter().filter(|entry| entry.is_dirty(context)).map(|entry| entry.path());
        if unsaved().eq(self.unsaved_documents.iter().map(PathBuf::as_path)) {
            return;
        }
        let is_one_saved = self.unsaved_documents.iter().any(|path| well.find(path).is_some_and(|entry| !entry.is_dirty(context)));
        self.unsaved_documents = unsaved().map(Path::to_owned).collect();
        if is_one_saved && self.state.can_change() {
            self.note_change(context);
        }
    }

    /// Notes that something may have changed just now, to be read after a pause.
    fn note_change(&mut self, context: &mut Context<'_, Self>) {
        let now = context.background_executor().now();
        self.changes = Some(Changes { first: self.changes.map_or(now, |changes| changes.first), last: now });
        self.read_after_pause(context);
    }

    /// Reads the changes, if there are any, when they have paused and the last read is long enough ago. While a read runs, its end comes back here.
    fn read_after_pause(&mut self, context: &mut Context<'_, Self>) {
        let (Some(changes), None) = (self.changes, &self.read) else { return };
        let after_changes = (changes.last + PAUSE).min(changes.first + LONGEST_PAUSE);
        let due = self.last_read.map_or(after_changes, |(end, duration)| after_changes.max(end + duration));
        let executor = context.background_executor();
        let pause = executor.timer(due.saturating_duration_since(executor.now()));
        self.pause = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            pause.await;
            if service.update(task_context, Self::start_read).is_err() {
                tracing::debug!("the Git service was gone before it read the changes");
            }
        }));
    }

    /// Starts reading the repository of the open solution, if any. All changes up to now are read with it.
    fn start_read(&mut self, context: &mut Context<'_, Self>) {
        let Some(folder) = &self.folder else { return };
        self.is_refresh_wanted = false;
        self.changes = None;
        self.pause = None;
        let running = self.reader.start_read(folder);
        let known = Arc::clone(&self.state);
        let executor = context.background_executor().clone();
        let started = executor.now();
        let read = context.background_spawn(async move {
            let reading = running.result.recv().await.ok();
            // Naming the whole value here keeps what ends the read until the result is there.
            drop(running);
            let data_folders = reading.as_ref().map_or_else(Vec::new, closed_folders);
            (data_folders, BackgroundDrop::new(known.after_read(reading), executor))
        });
        self.read = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let (data_folders, mut state) = read.await;
            let finished = service.update(task_context, |this, update_context| {
                for data_folder in data_folders {
                    ClosedFolders::close(update_context, data_folder);
                }
                this.finish_read(state.take().flatten(), started, update_context);
            });
            if finished.is_err() {
                tracing::debug!("the repository was read after the Git service was gone");
            }
        }));
        context.notify();
    }

    /// Takes over the result of the read that was started at `started`: `state`, or nothing when it is the same as before.
    fn finish_read(&mut self, state: Option<RepositoryState>, started: Instant, context: &mut Context<'_, Self>) {
        let now = context.background_executor().now();
        self.read = None;
        self.last_read = Some((now, now.saturating_duration_since(started)));
        if let Some(state) = state {
            self.show(state, context);
        }
        // Also when nothing has changed: a folder that was gone meanwhile has to be followed anew.
        if let Some(folders) = self.state.folders_to_follow() {
            self.follow_folders(folders);
        }
        if self.is_refresh_wanted {
            self.start_read(context);
        } else {
            self.read_after_pause(context);
        }
        context.notify();
    }

    /// Makes `state` the one that is shown, and gives it the next number.
    fn show(&mut self, state: RepositoryState, context: &mut Context<'_, Self>) {
        let replaced = mem::replace(&mut self.state, Arc::new(state));
        self.state_number = self.state_number.saturating_add(1);
        drop_in_background(replaced, context);
    }

    /// Follows `folders`, and no others any more.
    fn follow_folders(&self, folders: Vec<PathBuf>) {
        if self.followed_folders.try_send(folders).is_err() {
            tracing::debug!("no folders can be followed");
        }
    }
}

/// Returns the folders that hold the data of the repository that `reading` found, closed to agents by the name Git has for them and by the one behind links
/// (GITBASE-098). It looks at the disk.
fn closed_folders(reading: &RepositoryReading) -> Vec<ClosedFolder> {
    let folders = reading.snapshot().map_or(&[][..], |snapshot| &snapshot.data_folders);
    folders.iter().map(|folder| ClosedFolder::new(folder, GIT_FOLDER_REFUSAL).follow()).collect()
}

/// Follows the folders that arrive in `wanted_folders` with `folder_watch`, or with a new watch, and tells `service` about changes that matter.
async fn follow_changes(
    service: WeakEntity<GitService>,
    folder_watch: Option<(FolderWatch, FolderWatchEvents)>,
    wanted_folders: Receiver<Vec<PathBuf>>,
    context: &mut AsyncApp,
) {
    let started = match folder_watch {
        Some(watch) => Ok(watch),
        None => context.background_spawn(async { FolderWatch::start() }).await,
    };
    let (watch, mut events) = match started {
        Ok(watch) => watch,
        Err(error) => {
            tracing::warn!(%error, "what other programs change in the repository shows only when Rustide's window becomes active");
            return;
        }
    };
    let _watching = context.background_spawn(watch_folders(watch, wanted_folders));
    while let Some(event) = events.next().await {
        let Ok(state) = service.read_with(context, |this, _| Arc::clone(&this.state)) else { return };
        let is_change = context.background_spawn(async move { state.is_changed_by(&event) }).await;
        if is_change && service.update(context, GitService::note_change).is_err() {
            return;
        }
    }
}

/// Makes `watch` follow the folders that arrived last in `wanted_folders`, as long as there can be more. This can take long in a large folder.
async fn watch_folders(mut watch: FolderWatch, wanted_folders: Receiver<Vec<PathBuf>>) {
    let mut refused: Vec<PathBuf> = Vec::new();
    while let Ok(arrived) = wanted_folders.recv().await {
        let mut folders = arrived;
        while let Ok(later) = wanted_folders.try_recv() {
            folders = later;
        }
        let followed: Vec<PathBuf> = watch.folders().into_iter().map(|(folder, _)| folder).collect();
        for folder in folders.iter().filter(|folder| !followed.contains(folder)) {
            match watch.watch(folder, FolderDepth::WithSubfolders) {
                Ok(()) => refused.retain(|other| other != folder),
                Err(error) => {
                    // It is tried again after each read, but the log says so only once.
                    if !refused.contains(folder) {
                        tracing::warn!(%error, "what other programs change in this folder shows only when Rustide's window becomes active");
                        refused.push(folder.clone());
                    }
                }
            }
        }
        // This comes last, so that a folder inside another one always has something that watches it.
        for folder in followed.iter().filter(|folder| !folders.contains(folder)) {
            watch.unwatch(folder);
        }
    }
}
