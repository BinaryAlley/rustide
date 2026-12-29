//! The [`LaunchProfileService`] type: the launch profiles of the open solution, as their files have them (REFS-044, REFS-061 to REFS-063, REFS-065).

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    slice,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Subscription, Task};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_platform::{FolderDepth, FolderWatch, FolderWatchEvent, PathDestination};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DELETE_FILES, DocumentEntry, FileAccess, OpenSolutionSaves, RUN_PROGRAMS, SolutionService, StatusMessage,
};
use rustide_workspace::{LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProfiles, LaunchProfilesError, LaunchProfilesRead, SolutionSaves};
use serde_json::{Value, json};

/// How many of the last changes the state lists (REFS-060).
const RECENT_CHANGE_COUNT: usize = 20;

/// How long to wait after a change of a file by another program before it is read, since such a program often writes in several steps.
const SETTLING_TIME: Duration = Duration::from_millis(200);

/// What happened to the launch profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LaunchProfileEvent {
    /// The change with this number has made the profile with this key.
    Created {
        /// The number of the change.
        number: u64,
        /// The new profile.
        key: LaunchProfileKey,
    },
    /// A profile has another name, or is in the other file.
    Moved {
        /// What it was.
        from: LaunchProfileKey,
        /// What it is.
        to: LaunchProfileKey,
    },
    /// A change has ended. What it did is told before.
    Ended {
        /// The number of the change.
        number: u64,
        /// Why it was not made, as a sentence, if so.
        reason: Option<String>,
    },
}

/// What is changed at one time.
#[derive(Debug, Clone)]
enum ProfileWork {
    /// One change.
    One(LaunchProfileChange),
    /// Everything that was done in the page, of which all is made or nothing (REFS-067).
    Page {
        /// The changes, in order.
        changes: Vec<LaunchProfileChange>,
        /// What an agent needs for them.
        needs: &'static [&'static AgentPermission],
    },
}

impl ProfileWork {
    /// Returns the changes, in order.
    fn changes(&self) -> &[LaunchProfileChange] {
        match self {
            Self::One(change) => slice::from_ref(change),
            Self::Page { changes, .. } => changes,
        }
    }

    /// Returns what an agent needs for it (REFS-065).
    const fn needs(&self) -> &'static [&'static AgentPermission] {
        match self {
            Self::One(change) => needs_of(change),
            Self::Page { needs, .. } => needs,
        }
    }

    /// Makes the changes to `files`, writing with `saves` what `check` allows, and returns the key of the profile of each afterwards.
    ///
    /// # Errors
    ///
    /// Returns why they cannot be made.
    fn apply(
        &self,
        files: &LaunchProfiles,
        saves: &SolutionSaves,
        check: &dyn Fn(&Path) -> Result<(), String>,
    ) -> Result<Vec<LaunchProfileKey>, LaunchProfilesError> {
        match self {
            Self::One(change) => files.apply(change, saves, check).map(|key| vec![key]),
            Self::Page { changes, .. } => files.apply_all(changes, saves, check),
        }
    }
}

/// What was read of one of the two files.
#[derive(Debug, Default)]
struct ReadFile {
    /// Its profiles, as they were read last.
    profiles: Vec<LaunchProfile>,
    /// Why it cannot be read now, if so. The profiles are those of before then.
    problem: Option<LaunchProfilesError>,
}

impl ReadFile {
    /// Takes `read`, and returns the problem if it is a new one.
    fn take(&mut self, read: Result<Vec<LaunchProfile>, LaunchProfilesError>) -> Option<&LaunchProfilesError> {
        match read {
            Ok(profiles) => {
                *self = Self { profiles, problem: None };
                None
            }
            Err(error) => {
                let is_new = self.problem.as_ref() != Some(&error);
                self.problem = Some(error);
                self.problem.as_ref().filter(|_| is_new)
            }
        }
    }
}

/// How a change of the profiles went on (REFS-060).
#[derive(Debug, Clone, PartialEq, Eq)]
enum ChangeState {
    /// It waits or is being written.
    Writing,
    /// It is in the files.
    Succeeded,
    /// It was not made.
    Failed {
        /// Why, as a sentence.
        reason: String,
    },
}

/// One change of the profiles, as the state lists it.
#[derive(Debug)]
struct ChangeRecord {
    /// Its number, which grows with each change.
    number: u64,
    /// How it went on.
    state: ChangeState,
}

/// A change that is not begun yet.
#[derive(Debug)]
struct WaitingChange {
    /// Its number.
    number: u64,
    /// The solution that it is for.
    solution_path: PathBuf,
    /// What is changed.
    work: ProfileWork,
    /// For whom it is made.
    origin: CommandOrigin,
}

/// One reading of the files.
struct Reading {
    /// Its number, which grows with each reading.
    number: u64,
    /// The solution whose files are read.
    solution_path: PathBuf,
    /// What is read.
    task: Task<LaunchProfilesRead>,
}

/// The launch profiles of the open solution: it reads their files, follows what other programs write there, and makes one change after another.
#[derive(Debug)]
pub(crate) struct LaunchProfileService {
    /// The solution file of the open solution.
    solution_path: Option<PathBuf>,
    /// The file that is shared with others.
    shared: ReadFile,
    /// The user's own file.
    own: ReadFile,
    /// Whether the files were read once.
    is_read: bool,
    /// The number of the last reading that was begun.
    last_reading: u64,
    /// The number of the reading that was taken last. An earlier one that ends later is old.
    taken_reading: u64,
    /// The last changes, the newest first.
    changes: VecDeque<ChangeRecord>,
    /// The number of the last change.
    last_change: u64,
    /// The changes that are not begun yet, in order.
    waiting: VecDeque<WaitingChange>,
    /// Whether a change is being written.
    is_writing: bool,
    /// Follows the folder of the solution.
    watching: Option<Task<()>>,
    /// The subscription to the solution.
    _subscription: Subscription,
}

impl EventEmitter<LaunchProfileEvent> for LaunchProfileService {}

impl LaunchProfileService {
    /// Creates the service for the profiles of `solution`.
    pub(crate) fn create(app: &mut App, solution: &Entity<SolutionService>) -> Entity<Self> {
        app.new(|context: &mut Context<'_, Self>| Self {
            solution_path: None,
            shared: ReadFile::default(),
            own: ReadFile::default(),
            is_read: false,
            last_reading: 0,
            taken_reading: 0,
            changes: VecDeque::new(),
            last_change: 0,
            waiting: VecDeque::new(),
            is_writing: false,
            watching: None,
            _subscription: context.observe(solution, |this, observed, observer_context| {
                let path = observed.read(observer_context).session().map(|session| session.solution().path().to_path_buf());
                this.follow_solution(path, observer_context);
            }),
        })
    }

    /// Returns the profiles, those of the shared file first.
    pub(crate) fn all(&self) -> impl Iterator<Item = &LaunchProfile> {
        self.shared.profiles.iter().chain(&self.own.profiles)
    }

    /// Returns the profiles that can be chosen (REFS-063).
    pub(crate) fn choosable(&self) -> impl Iterator<Item = &LaunchProfile> {
        self.all().filter(|profile| !profile.is_duplicate)
    }

    /// Returns the profile with the key `key`, if there is one now.
    pub(crate) fn find(&self, key: &LaunchProfileKey) -> Option<&LaunchProfile> {
        self.choosable().find(|profile| profile.key == *key)
    }

    /// Returns the profile called `name`, in the file that `is_shared` says, if it says one.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that there is none, that there are two, or that the files were not read yet.
    pub(crate) fn resolve(&self, name: &str, is_shared: Option<bool>) -> Result<&LaunchProfile, String> {
        if !self.is_read {
            return Err("The launch profiles are still being read.".to_owned());
        }
        let is_meant = |profile: &&LaunchProfile| profile.key.name == name && is_shared.is_none_or(|wanted| wanted == profile.key.is_shared);
        let mut found = self.choosable().filter(is_meant);
        let first = found.next().ok_or_else(|| format!("There is no launch profile \"{name}\"."))?;
        if found.next().is_some() {
            return Err(format!("There are two launch profiles \"{name}\". Say with \"shared\" which one is meant."));
        }
        Ok(first)
    }

    /// Returns a sentence for each file that cannot be read now (REFS-061).
    pub(crate) fn problems(&self) -> Vec<String> {
        [&self.shared, &self.own].into_iter().filter_map(|file| file.problem.as_ref()).map(problem_text).collect()
    }

    /// Returns the last changes as the state lists them (REFS-060).
    pub(crate) fn changes_state(&self) -> Vec<Value> {
        let state_of = |record: &ChangeRecord| match &record.state {
            ChangeState::Writing => json!({ "number": record.number, "state": "writing" }),
            ChangeState::Succeeded => json!({ "number": record.number, "state": "succeeded" }),
            ChangeState::Failed { reason } => json!({ "number": record.number, "state": "failed", "reason": reason }),
        };
        self.changes.iter().map(state_of).collect()
    }

    /// Makes `change` for whoever runs the command, after those that wait, and returns its number.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that no solution is open or that its profiles were not read yet.
    pub(crate) fn request(&mut self, change: LaunchProfileChange, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.request_work(ProfileWork::One(change), context)
    }

    /// Makes all of `changes`, for which an agent `needs` these permissions, or none of them, as [`Self::request`] makes one, and returns their one number.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::request`] returns.
    pub(crate) fn request_all(
        &mut self,
        changes: Vec<LaunchProfileChange>,
        needs: &'static [&'static AgentPermission],
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        self.request_work(ProfileWork::Page { changes, needs }, context)
    }

    /// Returns whether the files were read once.
    pub(crate) const fn is_read(&self) -> bool {
        self.is_read
    }

    /// Returns whether the file that is shared, or the user's own, cannot be read now (REFS-061).
    pub(crate) const fn is_broken(&self, is_shared: bool) -> bool {
        let file = if is_shared { &self.shared } else { &self.own };
        file.problem.is_some()
    }

    /// Does `work` for whoever runs the command, after what waits, and returns its number.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::request`] returns.
    fn request_work(&mut self, work: ProfileWork, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let Some(solution_path) = self.solution_path.clone() else { return Err("There is no open solution.".to_owned()) };
        if !self.is_read {
            return Err("The launch profiles are still being read.".to_owned());
        }
        self.last_change = self.last_change.saturating_add(1);
        let number = self.last_change;
        self.changes.push_front(ChangeRecord { number, state: ChangeState::Writing });
        let mut place = 0_usize;
        self.changes.retain(|record| {
            place = place.saturating_add(1);
            place <= RECENT_CHANGE_COUNT || record.state == ChangeState::Writing
        });
        self.waiting.push_back(WaitingChange { number, solution_path, work, origin: CommandDispatcher::origin(context) });
        // It begins after the command has ended, so that what an agent may do is looked at once more then (REFS-065).
        context
            .spawn(async move |service, task_context| {
                if service.update(task_context, Self::go_on).is_err() {
                    tracing::debug!("a launch profile was to be changed after its service was gone");
                }
            })
            .detach();
        context.notify();
        Ok(number)
    }

    /// Reads and follows the files of the solution at `path`, if that is another one than before.
    fn follow_solution(&mut self, path: Option<PathBuf>, context: &mut Context<'_, Self>) {
        if self.solution_path == path {
            return;
        }
        self.solution_path = path;
        self.shared = ReadFile::default();
        self.own = ReadFile::default();
        self.is_read = false;
        self.watching = self.solution_path.clone().map(|solution_path| Self::follow_files(solution_path, context));
        self.read_again(context).detach();
        context.notify();
    }

    /// Reads the files of the solution at `solution_path` again whenever something else has written them (REFS-062).
    fn follow_files(solution_path: PathBuf, context: &Context<'_, Self>) -> Task<()> {
        let files = LaunchProfiles::of_solution(&solution_path);
        context.spawn(async move |service, task_context| {
            let Some(folder) = solution_path.parent().map(Path::to_path_buf) else { return };
            let started = task_context
                .background_spawn(async move {
                    let (mut watch, events) = FolderWatch::start()?;
                    watch.watch(&folder, FolderDepth::FolderOnly).map(|()| (watch, events))
                })
                .await;
            let (_watch, mut events) = match started {
                Ok(watch) => watch,
                Err(error) => {
                    tracing::warn!(%error, "what other programs do to the launch profiles is not followed");
                    return;
                }
            };
            // The first look finds what changed before the folder was followed.
            loop {
                let Ok(reading) = service.update(task_context, Self::read_again) else { return };
                reading.await;
                loop {
                    match events.next().await {
                        Some(FolderWatchEvent::Changed { paths }) if !paths.iter().any(|path| files.is_one_of_them(path)) => {}
                        Some(FolderWatchEvent::Changed { .. } | FolderWatchEvent::ChangesLost) => break,
                        None => return,
                    }
                }
                task_context.background_executor().timer(SETTLING_TIME).await;
            }
        })
    }

    /// Begins to read the files as they are now, if a solution is open.
    fn begin_reading(&mut self, context: &Context<'_, Self>) -> Option<Reading> {
        let solution_path = self.solution_path.clone()?;
        self.last_reading = self.last_reading.saturating_add(1);
        let files = LaunchProfiles::of_solution(&solution_path);
        Some(Reading { number: self.last_reading, solution_path, task: context.background_spawn(async move { files.read() }) })
    }

    /// Reads the files and takes what they hold.
    fn read_again(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let Some(reading) = self.begin_reading(context) else { return Task::ready(()) };
        context.spawn(async move |service, task_context| {
            let read = reading.task.await;
            if service.update(task_context, |this, update_context| this.take(reading.number, &reading.solution_path, read, update_context)).is_err() {
                tracing::debug!("the launch profiles were read after their service was gone");
            }
        })
    }

    /// Takes what the reading `number` has found for the solution at `solution_path`, unless a later one was taken or another solution is open.
    fn take(&mut self, number: u64, solution_path: &Path, read: LaunchProfilesRead, context: &mut Context<'_, Self>) {
        if self.solution_path.as_deref() != Some(solution_path) || number < self.taken_reading {
            return;
        }
        self.taken_reading = number;
        self.is_read = true;
        for (file, content) in [(&mut self.shared, read.shared), (&mut self.own, read.own)] {
            if let Some(problem) = file.take(content) {
                StatusMessage::set(context, problem_text(problem));
            }
        }
        context.notify();
    }

    /// Begins the next change that waits, unless one is being written.
    fn go_on(&mut self, context: &mut Context<'_, Self>) {
        while !self.is_writing {
            let Some(next) = self.waiting.pop_front() else { return };
            if self.solution_path.as_ref() != Some(&next.solution_path) {
                self.end_change(next.number, Err("its solution was closed".to_owned()), context);
                continue;
            }
            // The user may have switched the permission off since the command ran (MCPOPTIONS-041).
            let allowed = CommandDispatcher::run_for(context, next.origin, |app| {
                AgentPermissions::check_going_on(app, next.work.needs()).map(|()| (FileAccess::now(app), OpenSolutionSaves::now(app)))
            });
            match allowed {
                Ok(means) => self.write(next, means, context),
                Err(refusal) => self.end_change(next.number, Err(refusal), context),
            }
        }
    }

    /// Makes the change `next` to the files with `saves`, as far as `access` allows, reads them again and goes on.
    fn write(&mut self, next: WaitingChange, (access, saves): (FileAccess, SolutionSaves), context: &mut Context<'_, Self>) {
        self.is_writing = true;
        // Rustide waits for the files when it exits, as for those that are saved.
        let under_way = DocumentEntry::saves(context).begin();
        let WaitingChange { number, solution_path, work, .. } = next;
        let (files, applied_work) = (LaunchProfiles::of_solution(&solution_path), work.clone());
        let applying = context.background_spawn(async move {
            let followed = access.with_followed_folders();
            applied_work.apply(&files, &saves, &|path| followed.check(path, Some(&PathDestination::of(path))))
        });
        context
            .spawn(async move |service, task_context| {
                let applied = applying.await;
                drop(under_way);
                // The files are read before the change counts as made, so that the state has it then.
                let reading = service.update(task_context, Self::read_again);
                if let Ok(reading) = reading {
                    reading.await;
                }
                let ended = service.update(task_context, |this, update_context| {
                    this.is_writing = false;
                    if let Ok(keys) = &applied
                        && this.solution_path.as_ref() == Some(&solution_path)
                    {
                        for (change, key) in work.changes().iter().zip(keys) {
                            Self::tell(number, change, key, update_context);
                        }
                    }
                    this.end_change(number, applied.map(drop).map_err(|error| error.to_string()), update_context);
                    this.go_on(update_context);
                });
                if ended.is_err() {
                    tracing::debug!("a launch profile was written after its service was gone");
                }
            })
            .detach();
    }

    /// Tells the subscribers what `change`, the change `number`, has done, after which its profile is `key`.
    fn tell(number: u64, change: &LaunchProfileChange, key: &LaunchProfileKey, context: &mut Context<'_, Self>) {
        match change {
            LaunchProfileChange::Create { .. } | LaunchProfileChange::Copy { .. } => {
                context.emit(LaunchProfileEvent::Created { number, key: key.clone() });
            }
            LaunchProfileChange::Rename { profile, .. } | LaunchProfileChange::Share { profile, .. } => {
                context.emit(LaunchProfileEvent::Moved { from: profile.clone(), to: key.clone() });
            }
            LaunchProfileChange::Delete { .. }
            | LaunchProfileChange::SetAction { .. }
            | LaunchProfileChange::Move { .. }
            | LaunchProfileChange::Order { .. } => {}
        }
    }

    /// Notes how the change `number` ended, and says in the status bar why it was not made, if so.
    fn end_change(&mut self, number: u64, result: Result<(), String>, context: &mut Context<'_, Self>) {
        let mut told_reason = None;
        let state = match result {
            Ok(()) => ChangeState::Succeeded,
            Err(cause) => {
                let reason = format!("The launch profiles were not changed: {}.", cause.trim_end_matches('.'));
                StatusMessage::set(context, reason.clone());
                told_reason = Some(reason.clone());
                ChangeState::Failed { reason }
            }
        };
        if let Some(record) = self.changes.iter_mut().find(|record| record.number == number) {
            record.state = state;
        }
        context.emit(LaunchProfileEvent::Ended { number, reason: told_reason });
        context.notify();
    }
}

/// Returns what an agent needs for `change` (REFS-065).
const fn needs_of(change: &LaunchProfileChange) -> &'static [&'static AgentPermission] {
    match change {
        LaunchProfileChange::Delete { .. } => &[&RUN_PROGRAMS, &DELETE_FILES],
        LaunchProfileChange::Create { .. }
        | LaunchProfileChange::Copy { .. }
        | LaunchProfileChange::Rename { .. }
        | LaunchProfileChange::Share { .. }
        | LaunchProfileChange::SetAction { .. }
        | LaunchProfileChange::Move { .. }
        | LaunchProfileChange::Order { .. } => &[&RUN_PROGRAMS],
    }
}

/// Returns the sentence that tells of a file that cannot be read because of `problem`.
fn problem_text(problem: &LaunchProfilesError) -> String {
    format!("The launch profiles stay as they were read last: {problem}.")
}
