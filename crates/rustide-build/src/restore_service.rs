//! The [`RestoreService`] type, and [`register_restore`], which adds it to an application.

use std::{
    mem,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use parking_lot::Mutex;
use rustide_commands::{Command, CommandError, CommandId, CommandOrigin, Guarded, ReadingNeeds};
use rustide_host_protocol::{BuildSolutionRequest, RestoreChoice};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentWell, Evaluations, ExitProgress, ExitWork, FileAccess, GroupPlace, OPEN_SOLUTIONS, PackageRestoreEnd,
    PackageTurn, RESTORE_PACKAGES, RegistrationError, SettingsRegistry, SolutionEvent, SolutionService, StateRegistry, StatusBarGroup, StatusBarItem,
    StatusBarSide, StatusMessage, drop_in_background, exit_progress, register_exit_work, register_status_bar_group, set_package_turns, set_restore_reminder,
};
use rustide_workspace::{EvaluationClearance, EvaluationRefusal, EvaluationWork, OutputText, ProjectState, SolutionSession};
use serde_json::{Value, json};

use crate::{
    BuildOptions,
    active_restore::{ActiveRestore, RestoreCause},
    build_ending::BuildEnding,
    build_menu::RUNS_PROGRAMS,
    build_record::BuildRecord,
    build_reporter::{BuildReporter, BuildWriters, publish_entries},
    build_run::{BuildRun, EndOnDrop},
    build_service::{EXIT_PATIENCE, TAKE_OVER_INTERVAL, build_request},
    build_state::BuildState,
    build_status_bar::{CROSS_ICON, CROSS_PRIORITY, PROGRESS_PRIORITY},
    build_windows::VIEW_ERROR_LIST,
    change_turns::ChangeTurns,
    failed_project::FailedProject,
    later_restore::LaterRestore,
    restore_lines::{RESTORING, SWITCHED_OFF, failure_text},
    restore_need::{RestoreNeed, restore_need},
    restore_options::DOWNLOAD_MISSING,
    restore_turns::RestoreTurns,
    restored_by_build::RestoredByBuild,
    restored_packages::{RestoredPackages, projects_to_restore, unread_projects, usable_projects},
};

/// How long Rustide waits for more once a project was read that nobody had read when packages last came, before it looks at those that were read.
const READING_MOMENT: Duration = Duration::from_millis(250);

/// The name of the output and of the source of entries that restores write to (RESTORE-011).
pub(crate) const PACKAGES: &str = "Packages";

/// Cancels the running restore (RESTORE-010).
const CANCEL_RESTORE: CommandId = CommandId::new("packages.cancel-restore");

/// How far Rustide is with finding out whether the open solution lacks packages (RESTORE-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// It has not looked yet: the solution is still loading, the document on screen too, or a build runs.
    Due,
    /// It looks at the files.
    Running,
    /// Packages are missing, and restoring them waits for a person, because an agent has changed what the projects are made from (RESTORE-043).
    PutOff,
    /// Nothing more is done by itself until something else changes what the projects are made from (RESTORE-004).
    Done,
}

/// Restores the packages of the open solution, by itself when some are missing after it was opened, and when the user asks for it.
///
/// At most one restore runs, in a process like that of a build and with the same means: [`BuildRun`], [`BuildRecord`] and [`BuildReporter`]. The builds tell
/// this service when they start and end, so that the two never run at once, and observe it to go on when it has ended (RESTORE-020).
#[derive(Debug)]
pub(crate) struct RestoreService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents, of which the one on screen comes first (RESTORE-002).
    documents: Entity<DocumentWell>,
    /// How the processes are run.
    options: BuildOptions,
    /// The output.
    output: OutputText,
    /// Where the restores write to.
    reporter: Arc<Mutex<BuildReporter>>,
    /// Tells that a restore changed.
    changes: Sender<()>,
    /// The number of the last restore.
    last_number: u64,
    /// The running or last restore of the open solution.
    current: Option<ActiveRestore>,
    /// The restores of solutions that were closed, whose processes are ending.
    stopping: Vec<Arc<BuildRecord>>,
    /// Those that wait until no restore runs. Each channel closes then.
    idle_waiters: Vec<Sender<()>>,
    /// Which opening of a solution the fields below are about ([`SolutionService::closing_count`]).
    opening: u64,
    /// Whether the solution was looked at.
    look: Look,
    /// Looks at the files, while it does. Dropping it gives that up.
    looking: Option<Task<()>>,
    /// Whether packages were missing when Rustide looked last.
    is_missing: bool,
    /// When the build that runs was started, if one does.
    build_start: Option<SystemTime>,
    /// Who wants the packages restored after what runs now (RESTORE-045).
    later: LaterRestore,
    /// The part of that in whose place the build that runs restores.
    in_build: LaterRestore,
    /// Who changes the packages of the solution, and who waits for that (NUGET-058).
    turns: ChangeTurns,
    /// Whether something else has changed what the projects are made from while the build that runs did (RESTORE-004).
    is_changed_in_build: bool,
    /// The projects that nobody had read yet when packages last came. Whether some came for them is found out once they are read (RESTORE-054).
    unread: Vec<PathBuf>,
    /// Looks at those of them that were read meanwhile, if some were.
    reading_look: Option<Task<()>>,
    /// Tells the observers about changes.
    _following: Task<()>,
    /// Publishes new entries.
    _publishing: Task<()>,
    /// The subscriptions to the solution, to its documents and to the end of Rustide.
    _subscriptions: Vec<Subscription>,
}

impl RestoreService {
    /// Creates the service for `solution`, which waits for `documents`, runs its processes as `options` say and writes to `writers`.
    fn new(
        solution: &Entity<SolutionService>,
        documents: &Entity<DocumentWell>,
        options: BuildOptions,
        writers: BuildWriters,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let (changes, signals) = async_channel::bounded(1);
        let BuildWriters { output, reporter, unpublished } = writers;
        let reporter = Arc::new(Mutex::new(reporter));
        let subscriptions = vec![
            context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
            context.subscribe(solution, |this, _, event, subscriber_context| this.follow_change(event, subscriber_context)),
            context.observe(documents, |this, _, observer_context| this.look_when_ready(observer_context)),
            context.on_app_quit(|this, _| {
                this.end_current();
                async {}
            }),
        ];
        let publishing = publish_entries(Arc::clone(&reporter), unpublished, context.background_executor().clone());
        Self {
            solution: solution.clone(),
            documents: documents.clone(),
            options,
            output,
            reporter,
            changes,
            last_number: 0,
            current: None,
            stopping: Vec::new(),
            idle_waiters: Vec::new(),
            opening: solution.read(context).closing_count(),
            look: Look::Due,
            looking: None,
            is_missing: false,
            build_start: None,
            later: LaterRestore::default(),
            in_build: LaterRestore::default(),
            turns: ChangeTurns::default(),
            is_changed_in_build: false,
            unread: Vec::new(),
            reading_look: None,
            _following: context.spawn(async move |service, task_context| {
                while signals.recv().await.is_ok() {
                    if service.update(task_context, Self::take_over).is_err() {
                        break;
                    }
                    task_context.background_executor().timer(TAKE_OVER_INTERVAL).await;
                }
            }),
            _publishing: context.background_spawn(publishing),
            _subscriptions: subscriptions,
        }
    }

    /// Registers the commands, which keep `service` alive.
    fn register_commands(service: &Entity<Self>, app: &mut App) -> Result<(), CommandError> {
        let restored = service.clone();
        let restore = Rc::new(move |_: &_, handler_app: &mut App| restored.update(handler_app, Self::restore));
        CommandDispatcher::register(app, Command::new(RESTORE_PACKAGES, "Restore NuGet Packages").with_agent_access(RUNS_PROGRAMS), Some(restore))?;
        let further = Rc::new(|_: &_, asked_app: &App| Ok(Evaluations::further_needs(asked_app, EvaluationWork::Build)));
        CommandDispatcher::set_further_agent_needs(app, RESTORE_PACKAGES, further);
        let asked = service.clone();
        CommandDispatcher::set_enablement(app, RESTORE_PACKAGES, Rc::new(move |enabled_app| asked.read(enabled_app).check_may_restore(enabled_app).is_ok()));
        let checked = service.clone();
        CommandDispatcher::set_run_check(app, RESTORE_PACKAGES, Rc::new(move |checked_app| checked.read(checked_app).check_may_restore(checked_app)));
        let reminded = service.clone();
        set_restore_reminder(app, Rc::new(move |asking_app| reminded.update(asking_app, Self::remember)));
        let cancelled = service.clone();
        let cancel = Rc::new(move |_: &_, handler_app: &mut App| cancelled.update(handler_app, Self::cancel));
        CommandDispatcher::register(app, Command::new(CANCEL_RESTORE, "Cancel Restoring Packages").with_icon(CROSS_ICON), Some(cancel))?;
        let running = service.clone();
        CommandDispatcher::set_enablement(app, CANCEL_RESTORE, Rc::new(move |enabled_app| running.read(enabled_app).can_cancel()));
        Ok(())
    }

    /// Adds the moving bar and the cross to the status bar, in the place for what runs (RESTORE-010).
    fn register_status_bar(service: &Entity<Self>, app: &mut App) -> Result<(), RegistrationError> {
        let shown = service.clone();
        let items = Rc::new(move |drawn_app: &App| shown.read(drawn_app).status_items());
        register_status_bar_group(app, StatusBarGroup { id: "packages.running", side: StatusBarSide::Running, place: GroupPlace::new(200), items })
    }

    /// Registers the state (RESTORE-040, RESTORE-055).
    fn register_state(service: &Entity<Self>, app: &mut App) -> Result<(), &'static str> {
        let shown = service.clone();
        StateRegistry::register(
            app,
            RESTORE_PACKAGES.as_str(),
            "Whether the packages of the open solution are being restored; what started the running or last restore (opening, which means Rustide itself, or command); how it ended (succeeded, failed or cancelled); isAnotherRemembered, only while another restore is to follow what runs now; and the projects whose packages could not be restored, each with its name, path and reasons. Of a project in a folder that is closed to AI agents, an agent reads no reasons, and withheld says so.",
            Rc::new(move |reader_app| shown.read(reader_app).status(reader_app)),
        )
    }

    /// Returns whether a restore of the open solution runs.
    pub(crate) fn is_running(&self) -> bool {
        self.current.as_ref().is_some_and(|restore| !restore.is_over)
    }

    /// Returns whether a build has to wait: a restore runs (RESTORE-020), or the packages of the open solution are being changed (NUGET-058).
    pub(crate) fn is_busy(&self) -> bool {
        self.is_running() || self.turns.is_taken()
    }

    /// Puts a change of packages into the queue, and returns what gives it its turn: at once unless a build, a restore or another change runs (NUGET-058).
    pub(crate) fn take_turn(&mut self, context: &mut Context<'_, Self>) -> Receiver<PackageTurn> {
        let turn = self.turns.wait();
        self.give_turn(context);
        turn
    }

    /// Lets the next change of packages begin, if one waits and nothing else runs or was asked for before.
    fn give_turn(&mut self, context: &mut Context<'_, Self>) {
        if self.is_busy() || self.build_start.is_some() || !self.later.is_empty() || exit_progress(context) != ExitProgress::Running {
            return;
        }
        let Some((number, released)) = self.turns.give() else { return };
        let ending = context.spawn(async move |service, task_context| {
            let _closed = released.recv().await;
            let ended = service.update(task_context, |this, update_context| {
                if this.turns.end(number) {
                    this.take_over(update_context);
                }
            });
            if ended.is_err() {
                tracing::debug!("a change of packages ended after the build feature was gone");
            }
        });
        ending.detach();
        context.notify();
    }

    /// Returns what finds out in the background whether packages are missing or out of date (RESTORE-003).
    pub(crate) fn needs_restore(&self, context: &Context<'_, Self>) -> Task<bool> {
        let Some(session) = self.solution.read(context).session().cloned() else { return Task::ready(false) };
        context.background_spawn(async move { restore_need(&projects_to_restore(&session)).is_some() })
    }

    /// Restores the packages for the change whose turn it is, on behalf of `origin`, and returns what tells how that ended. A person has asked for it a while
    /// ago, so what an agent has written meanwhile is not restored with it (RESTORE-045); an agent is asked for what it needs now (NUGET-067). For an agent
    /// only the projects that it may use are restored, with what these need (NUGET-100).
    pub(crate) fn restore_in_turn(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<Receiver<PackageRestoreEnd>, String> {
        self.check_can_restore(context)?;
        let (origin, clearance) = match origin {
            CommandOrigin::Agent(_) => (origin, Evaluations::clear_for(context, origin, EvaluationWork::Build)?),
            CommandOrigin::User | CommandOrigin::Rustide => (CommandOrigin::Rustide, Evaluations::clear_for_rustide(context, EvaluationWork::Build)?),
        };
        let access = FileAccess::of(context, origin);
        self.start_with(RestoreCause::Command, (origin, clearance), Some(access).filter(|limited| !limited.is_unrestricted()), context);
        Ok(self.turns.wait_for_restore())
    }

    /// Returns whether the last restore of the open solution brought all packages that it needs now: Rustide has added no project and changed no reference
    /// since it began (RESTORE-054).
    pub(crate) fn has_restored_everything(&self, app: &App) -> bool {
        let change_count = self.solution.read(app).package_change_count();
        let brought_all = |restore: &ActiveRestore| restore.record.state() == BuildState::Succeeded && restore.known_change_count == Some(change_count);
        self.current.as_ref().is_some_and(|restore| restore.is_over && brought_all(restore))
    }

    /// Returns what keeps the packages from being restored now (RESTORE-022, RESTORE-030).
    fn check_may_restore(&self, app: &App) -> Result<(), String> {
        self.check_can_restore(app)?;
        let refusal = if self.is_running() {
            "The packages are being restored already."
        } else if self.turns.is_taken() {
            "The packages of a project are being changed, which restores them too."
        } else if self.build_start.is_some() {
            "A build is running, so no packages can be restored until it has ended."
        } else {
            return Ok(());
        };
        Err(refusal.to_owned())
    }

    /// Returns what keeps the packages from being restored whatever runs.
    pub(crate) fn check_can_restore(&self, app: &App) -> Result<(), String> {
        if !SettingsRegistry::get(app, &DOWNLOAD_MISSING) {
            Err("Restoring packages is switched off in Tools > Options.".to_owned())
        } else if self.solution.read(app).session().is_none() {
            Err("There is no solution whose packages could be restored.".to_owned())
        } else {
            Ok(())
        }
    }

    /// Returns whether a restore runs that is not being cancelled yet.
    fn can_cancel(&self) -> bool {
        self.current.as_ref().is_some_and(|restore| !restore.is_over && restore.record.state().can_be_cancelled())
    }

    /// Returns what the status bar shows beside its text: something only while a restore runs.
    fn status_items(&self) -> Vec<StatusBarItem> {
        if !self.is_running() {
            return Vec::new();
        }
        let progress = StatusBarItem::from_endless_progress().with_id("packages.progress").with_priority(PROGRESS_PRIORITY);
        let cross = StatusBarItem::from_icon(CROSS_ICON).with_command(CANCEL_RESTORE).with_tooltip(|_| "Cancel Restoring Packages".into());
        vec![progress, cross.with_priority(CROSS_PRIORITY)]
    }

    /// Returns the state `packages.restore`.
    fn status(&self, app: &App) -> Value {
        let current = self.current.as_ref();
        let result = current.filter(|restore| restore.is_over).map(|restore| restore.record.state().name());
        let failed: Vec<Value> = current.map_or_default(|restore| restore.record.failed_projects()).iter().map(|project| project.to_json(app)).collect();
        let mut status = json!({
            "isRunning": self.is_running(),
            "startedBy": current.map(|restore| restore.cause.name()),
            "result": result,
            "failedProjects": failed,
        });
        // Who has asked for it is said to nobody (RESTORE-055).
        if let Some(fields) = status.as_object_mut().filter(|_| !self.later.is_empty()) {
            fields.insert("isAnotherRemembered".to_owned(), json!(true));
        }
        status
    }

    /// Restores the packages because someone asked for it, whether it seems needed or not (RESTORE-022).
    fn restore(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_may_restore(context)?;
        let clearance = Evaluations::clear(context, EvaluationWork::Build)?;
        self.start(RestoreCause::Command, CommandDispatcher::origin(context), clearance, context);
        Ok(())
    }

    /// Remembers that whoever is behind what runs right now wants the packages restored after the restore or build that runs, and returns whether that is so.
    /// An agent that lacks something for it now is not remembered (RESTORE-045).
    fn remember(&mut self, context: &mut Context<'_, Self>) -> bool {
        let has_to_wait = self.check_can_restore(context).is_ok() && (self.is_busy() || self.build_start.is_some());
        if !has_to_wait || exit_progress(context) != ExitProgress::Running {
            return false;
        }
        let origin = CommandDispatcher::origin(context);
        let cleared = Evaluations::clear(context, EvaluationWork::Build).map(|clearance| self.later.add(origin, clearance));
        context.notify();
        cleared.is_ok()
    }

    /// Starts the restore that was remembered if a person has asked for it and it may start now, and returns whether it did. It stays remembered while what an
    /// agent has written waits for a person (RESTORE-054).
    pub(crate) fn start_later_for_person(&mut self, context: &mut Context<'_, Self>) -> bool {
        let may_start = self.later.is_for_person() && Evaluations::clear_for_rustide(context, EvaluationWork::Build).is_ok();
        may_start && self.start_later(context)
    }

    /// Starts the restore that was remembered, if one was, and returns whether it did. What a person has asked for starts as something that Rustide does by
    /// itself, because nobody asks for it just then: what an agent has written meanwhile waits for a person, unless an agent that has asked too may have it
    /// restored. What only an agent has asked for starts for that agent, which is asked for its permissions right before the process starts (RESTORE-045).
    pub(crate) fn start_later(&mut self, context: &mut Context<'_, Self>) -> bool {
        if self.later.is_empty() {
            return false;
        }
        let later = mem::take(&mut self.later);
        let is_for_person = later.is_for_person();
        if self.check_can_restore(context).is_err() {
            if is_for_person {
                // Rustide looks once more, and says what is missing.
                self.look = Look::Due;
            }
            return false;
        }
        let refusal = match is_for_person.then(|| Evaluations::clear_for_rustide(context, EvaluationWork::Build)) {
            Some(Ok(clearance)) => {
                self.start(RestoreCause::Command, CommandOrigin::Rustide, clearance, context);
                return true;
            }
            Some(Err(refusal)) => Some(refusal),
            None => None,
        };
        let agent = later.into_agent().filter(|(origin, _)| refusal.is_none() || Evaluations::clear_for(context, *origin, EvaluationWork::Build).is_ok());
        if let Some((origin, clearance)) = agent {
            self.start(RestoreCause::Command, origin, clearance, context);
            return true;
        }
        if let Some(waiting) = refusal {
            self.look = Look::PutOff;
            StatusMessage::set(context, waiting);
        }
        false
    }

    /// Starts to restore the packages of the open solution because of `cause` and on behalf of `origin`, as `clearance` allows.
    fn start(&mut self, cause: RestoreCause, origin: CommandOrigin, clearance: EvaluationClearance, context: &mut Context<'_, Self>) {
        self.start_with(cause, (origin, clearance), None, context);
    }

    /// Does what [`Self::start`] does only for the projects that `access` lets somebody use, or for all without it.
    fn start_with(
        &mut self,
        cause: RestoreCause,
        (origin, clearance): (CommandOrigin, EvaluationClearance),
        access: Option<FileAccess>,
        context: &mut Context<'_, Self>,
    ) {
        let Some(session) = self.solution.read(context).session().cloned() else { return };
        self.look = Look::Done;
        // This restore takes the place of what Rustide may be looking for, so nothing is tried again by itself when it fails (RESTORE-014).
        drop(self.looking.take());
        self.last_number = self.last_number.saturating_add(1);
        let solution_path = session.solution().path().to_path_buf();
        let mut request = build_request(&solution_path, RestoreChoice::Only, context);
        let record = Arc::new(BuildRecord::new(self.last_number, solution_path, self.changes.clone()).restoring());
        self.current = Some(ActiveRestore::new(Arc::clone(&record), cause));
        drop_in_background(self.output.clear(), context);
        StatusMessage::set(context, RESTORING);
        // What is there now is compared with what is there afterwards, so the process starts only once that was looked at.
        let looking = look_at_packages(session.clone(), context);
        let choosing = access.map(|limited| context.background_spawn(async move { usable_projects(&session, &limited) }));
        let starting = context.spawn(async move |service, task_context| {
            let before = looking.await;
            if let Some(chosen) = choosing {
                request.project_paths = chosen.await;
            }
            let started = service.update(task_context, |this, update_context| {
                let cleared = match cause {
                    RestoreCause::Opening => this.check_opener(update_context).map(|()| clearance),
                    RestoreCause::Command => Evaluations::clear_waiting(update_context, origin, clearance, EvaluationWork::Build),
                };
                this.start_process(record, request, cleared, before, update_context);
            });
            if started.is_err() {
                tracing::debug!("packages were to be restored after the build feature was gone");
            }
        });
        starting.detach();
        context.notify();
    }

    /// Starts the process of the restore of `record`, unless that was cancelled meanwhile. `before` is what was there until now. When `cleared` is a refusal,
    /// the restore ends as failed with its words, and there is no process (RESTORE-049, RESTORE-050).
    fn start_process(
        &mut self,
        record: Arc<BuildRecord>,
        request: BuildSolutionRequest,
        cleared: Result<EvaluationClearance, String>,
        before: RestoredPackages,
        context: &mut Context<'_, Self>,
    ) {
        let Some(restore) = self.current.as_mut().filter(|restore| restore.record.number() == record.number()) else { return };
        if record.state() != BuildState::Running {
            return;
        }
        let reporter = Arc::clone(&self.reporter);
        match cleared {
            Ok(clearance) => {
                // A restore of some projects does not bring everything that has changed.
                let is_of_all = request.project_paths.is_none();
                let run = BuildRun::start(record, reporter, request, clearance, Arc::clone(&self.options.connect));
                restore.run = Some(EndOnDrop::new(run));
                restore.before = Some(before);
                restore.known_change_count = is_of_all.then(|| self.solution.read(context).package_change_count());
            }
            Err(refusal) => context.background_spawn(async move { reporter.lock().refuse(&record, refusal) }).detach(),
        }
        context.notify();
    }

    /// Checks whether a restore that nobody asked for may begin: after an agent has opened the solution it is the agent's, which needs Open Solutions still
    /// (RESTORE-050).
    fn check_opener(&self, app: &App) -> Result<(), String> {
        if self.solution.read(app).is_opened_by_agent() { AgentPermissions::check_waiting(app, &[&OPEN_SOLUTIONS]) } else { Ok(()) }
    }

    /// Cancels the running restore (RESTORE-010), and with it the one that was remembered, though not what a person has asked for when an agent cancels
    /// (RESTORE-045).
    pub(crate) fn cancel(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(restore) = self.current.as_mut().filter(|restore| restore.record.start_cancelling()) else {
            return Err("No packages are being restored.".to_owned());
        };
        self.later.cancel(CommandDispatcher::origin(context));
        if let Some(handle) = &restore.run {
            let run = Arc::clone(handle.run());
            run.cancel();
            let limit = context.background_executor().timer(self.options.cancel_limit);
            restore.limit = Some(context.background_spawn(async move {
                limit.await;
                run.end_by_force();
            }));
        } else {
            // Its process was not started yet, and will not be.
            restore.record.finish(&restore.record.outcome(&BuildEnding::Cancelled));
        }
        context.notify();
        Ok(())
    }

    /// Ends the process of the running restore at once, without waiting for it, and shows nothing of it any more (RESTORE-021). Returns the restore, if one
    /// ran.
    fn end_current(&mut self) -> Option<Arc<BuildRecord>> {
        let restore = self.current.take().filter(|restore| !restore.is_over)?;
        restore.record.abandon();
        restore.record.start_cancelling();
        match &restore.run {
            // Its process is told right here, as `restore` is dropped, and the restore counts as ended once the process is gone.
            Some(handle) => handle.run().end_by_force(),
            None if restore.record.state().is_running() => restore.record.finish(&restore.record.outcome(&BuildEnding::Cancelled)),
            None => {}
        }
        self.stopping.push(Arc::clone(&restore.record));
        Some(restore.record)
    }

    /// Ends the running restore because Rustide exits, and returns what is ready once its process is gone.
    fn finish_restores(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.look = Look::Done;
        self.later = LaterRestore::default();
        self.in_build = LaterRestore::default();
        self.turns = ChangeTurns::default();
        self.end_current();
        let (waiter, idle) = async_channel::bounded::<()>(1);
        self.idle_waiters.push(waiter);
        self.release_waiters();
        context.notify();
        context.background_spawn(async move {
            let _closed = idle.recv().await;
            Ok(())
        })
    }

    /// Lets those go on that wait until no restore runs, if so.
    fn release_waiters(&mut self) {
        self.stopping.retain(|record| record.state().is_running());
        if self.stopping.is_empty() && !self.is_running() {
            self.idle_waiters.clear();
        }
    }

    /// Ends what belongs to a solution that was closed, and looks at the one that is open.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let opening = self.solution.read(context).closing_count();
        if mem::replace(&mut self.opening, opening) != opening {
            self.look = Look::Due;
            drop(self.looking.take());
            self.is_missing = false;
            self.build_start = None;
            self.later = LaterRestore::default();
            self.in_build = LaterRestore::default();
            self.turns.close();
            self.is_changed_in_build = false;
            self.unread.clear();
            self.reading_look = None;
            // The output and the Error List were emptied before this was told, so something may have been written in between.
            if let Some(record) = self.end_current() {
                let reporter = Arc::clone(&self.reporter);
                context.background_spawn(async move { reporter.lock().withdraw(&record) }).detach();
            }
            context.notify();
        }
        self.look_at_read_projects(context);
        self.look_when_ready(context);
    }

    /// Looks once more whether packages are missing when `event` says that something else has changed what the projects are made from (RESTORE-004).
    fn follow_change(&mut self, event: &SolutionEvent, context: &mut Context<'_, Self>) {
        if !matches!(event, SolutionEvent::ProjectsReadAgain { .. }) || exit_progress(context) != ExitProgress::Running {
            return;
        }
        self.is_changed_in_build = self.build_start.is_some();
        if matches!(self.look, Look::Running | Look::Done) {
            drop(self.looking.take());
            self.look = Look::Due;
        }
        self.look_when_ready(context);
    }

    /// Looks in the background whether packages are missing, once the tree is complete and the document on screen can be used (RESTORE-002, RESTORE-003).
    fn look_when_ready(&mut self, context: &mut Context<'_, Self>) {
        let is_waiting = match self.look {
            Look::Due => true,
            Look::PutOff => Evaluations::clear_for_rustide(context, EvaluationWork::Build).is_ok(),
            Look::Running | Look::Done => false,
        };
        let is_something_first = self.build_start.is_some() || self.is_busy() || !self.later.is_empty();
        if !is_waiting || is_something_first || !self.is_all_shown(context) {
            return;
        }
        let Some(session) = self.solution.read(context).session().cloned() else { return };
        if self.look == Look::PutOff {
            StatusMessage::take_back(context, &Evaluations::refusal_text(EvaluationRefusal::Waits));
        }
        let looking = context.background_spawn(async move { restore_need(&projects_to_restore(&session)) });
        self.look = Look::Running;
        self.looking = Some(context.spawn(async move |service, task_context| {
            let need = looking.await;
            if service.update(task_context, |this, update_context| this.take_in(need, update_context)).is_err() {
                tracing::debug!("the packages were looked at after the build feature was gone");
            }
        }));
    }

    /// Returns whether the tree shows all projects and the document on screen can be used.
    fn is_all_shown(&self, app: &App) -> bool {
        !self.solution.read(app).is_loading() && self.documents.read(app).active().is_none_or(|document| !document.is_loading(app))
    }

    /// Takes in what Rustide found when it looked: nothing, or `need`, and starts to restore then.
    fn take_in(&mut self, need: Option<RestoreNeed>, context: &mut Context<'_, Self>) {
        self.is_missing = need.is_some();
        self.look = Look::Done;
        let Some(RestoreNeed { project, reason }) = need else { return };
        tracing::info!(?project, ?reason, "the solution lacks packages");
        if !SettingsRegistry::get(context, &DOWNLOAD_MISSING) {
            StatusMessage::set(context, SWITCHED_OFF);
        } else if self.build_start.is_some() || self.is_busy() {
            // It has started meanwhile. What it leaves behind is looked at afterwards.
            self.look = Look::Due;
        } else {
            match Evaluations::clear_for_rustide(context, EvaluationWork::Build) {
                Ok(clearance) => match self.check_opener(context) {
                    Ok(()) => self.start(RestoreCause::Opening, CommandDispatcher::origin(context), clearance, context),
                    Err(refusal) => StatusMessage::set(context, refusal),
                },
                Err(refusal) => {
                    self.look = Look::PutOff;
                    StatusMessage::set(context, refusal);
                }
            }
        }
    }

    /// Shows what changed, ends what belongs to a restore that has ended, and starts the one that was remembered once nothing runs any more. A build that waits
    /// decides itself what comes first.
    fn take_over(&mut self, context: &mut Context<'_, Self>) {
        if self.current.as_ref().is_some_and(|restore| !restore.is_over && !restore.record.state().is_running()) {
            self.show_end(context);
        }
        self.release_waiters();
        if !self.is_busy() && self.build_start.is_none() {
            self.start_later(context);
        }
        self.give_turn(context);
        self.look_when_ready(context);
        context.notify();
    }

    /// Says how the current restore ended, and has the solution loaded again for the language services if packages came (RESTORE-012, RESTORE-014).
    fn show_end(&mut self, context: &mut Context<'_, Self>) {
        let Some(restore) = &mut self.current else { return };
        restore.is_over = true;
        restore.run = None;
        restore.limit = None;
        let (state, before) = (restore.record.state(), restore.before.take());
        self.turns.tell_restore_end(|| match state {
            BuildState::Succeeded => PackageRestoreEnd::Succeeded,
            BuildState::Cancelled => PackageRestoreEnd::Cancelled,
            BuildState::Failed | BuildState::NotStarted | BuildState::Waiting | BuildState::Running | BuildState::Cancelling => {
                PackageRestoreEnd::Failed { reasons: restore.record.failed_projects().into_iter().flat_map(|project| project.reasons).collect() }
            }
        });
        if state == BuildState::Failed {
            show_failure(&restore.record.failed_projects(), context);
        } else {
            StatusMessage::take_back(context, RESTORING);
        }
        if state == BuildState::Succeeded {
            self.is_missing = false;
        }
        let Some((before, session)) = before.zip(self.solution.read(context).session().cloned()) else { return };
        let (opening, load_start) = (self.opening, self.solution.read(context).language_load_start());
        let looking = context.background_spawn(async move { (before.has_changed(&projects_to_restore(&session), load_start), unread_projects(&session)) });
        let comparing = context.spawn(async move |service, task_context| {
            let (has_changed, unread) = looking.await;
            let compared = service.update(task_context, |this, update_context| {
                if has_changed {
                    this.load_again(opening, update_context);
                }
                this.follow_unread(opening, unread, update_context);
            });
            if compared.is_err() {
                tracing::debug!("packages were restored after the build feature was gone");
            }
        });
        comparing.detach();
    }

    /// Has the solution loaded again for the language services, because its packages have changed (RESTORE-012), unless the one of `opening` is not open any
    /// more.
    fn load_again(&self, opening: u64, context: &mut Context<'_, Self>) {
        if self.solution.read(context).closing_count() == opening {
            self.solution.update(context, SolutionService::load_language_services_again);
        }
    }

    /// Takes note that the projects `unread` of the solution of `opening` were not read yet when packages last came.
    fn follow_unread(&mut self, opening: u64, unread: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        if self.opening == opening {
            self.unread = unread;
            self.look_at_read_projects(context);
        }
    }

    /// Waits a moment once one of the unread projects was read, and looks then at all that were read by that time. Projects that are added together are read
    /// shortly after one another, and the solution is loaded once for all of them.
    fn look_at_read_projects(&mut self, context: &Context<'_, Self>) {
        let session = self.solution.read(context).session().filter(|_| self.reading_look.is_none());
        let is_read = |project: &PathBuf| session.is_some_and(|open| !matches!(open.project_state(project), Some(ProjectState::Loading)));
        if !self.unread.iter().any(is_read) {
            return;
        }
        let opening = self.opening;
        self.reading_look = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(READING_MOMENT).await;
            let Ok(Some(looking)) = service.update(task_context, |this, update_context| this.compare_read_projects(update_context)) else { return };
            let have_come = looking.await;
            let taken_in = service.update(task_context, |this, update_context| {
                if this.opening != opening {
                    return;
                }
                this.reading_look = None;
                if have_come {
                    this.load_again(opening, update_context);
                }
                this.look_at_read_projects(update_context);
            });
            if taken_in.is_err() {
                tracing::debug!("a project was read after the build feature was gone");
            }
        }));
    }

    /// Takes those that were read out of the unread projects, and returns what finds out in the background whether packages came for one of them since the
    /// language services last began to load the solution (RESTORE-054); `None` when no solution is open.
    fn compare_read_projects(&mut self, context: &Context<'_, Self>) -> Option<Task<bool>> {
        let solution = self.solution.read(context);
        let session = solution.session()?;
        let load_start = solution.language_load_start();
        let mut read = Vec::new();
        self.unread.retain(|project| match session.project_state(project) {
            Some(ProjectState::Loading) => true,
            Some(ProjectState::Loaded(loaded)) => {
                read.extend(loaded.restore.clone().map(|files| (project.clone(), files)));
                false
            }
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) | None => false,
        });
        Some(context.background_spawn(async move { load_start.is_some_and(|time| RestoredPackages::have_come_since(&read, time)) }))
    }

    /// Takes note that a build starts, so that none is restored by itself meanwhile.
    pub(crate) fn build_started(&mut self, context: &mut Context<'_, Self>) {
        self.build_start = Some(SystemTime::now());
        context.notify();
    }

    /// Takes the errors of the last restore away, because the build that begins now restores itself and says what is missing. It does so in the place of a
    /// restore that was remembered (RESTORE-045).
    pub(crate) fn build_restores(&mut self, context: &Context<'_, Self>) {
        self.in_build = mem::take(&mut self.later);
        let reporter = Arc::clone(&self.reporter);
        context.background_spawn(async move { reporter.lock().forget_restore() }).detach();
    }

    /// Takes away the errors that the last restore found in `projects`, because the build of these that begins now restores them itself. A restore that was
    /// remembered is for the whole solution, so it still follows (RESTORE-045).
    pub(crate) fn build_restores_projects(&self, projects: Vec<PathBuf>, context: &Context<'_, Self>) {
        let reporter = Arc::clone(&self.reporter);
        context.background_spawn(async move { reporter.lock().forget_restore_of(&projects) }).detach();
    }

    /// Takes note that the build has ended in `state`. If `restored` says that it could restore packages, Rustide looks whether some came. After one that
    /// could restore those of the whole solution it does not restore by itself: what is missing still could not be restored. What was remembered while it
    /// ran follows (RESTORE-045).
    pub(crate) fn build_ended(&mut self, restored: RestoredByBuild, state: BuildState, context: &mut Context<'_, Self>) {
        let Some(started_at) = self.build_start.take() else { return };
        let in_build = mem::take(&mut self.in_build);
        if state == BuildState::Cancelled {
            self.later.put_back(in_build);
        }
        if !self.later.is_empty() && self.changes.try_send(()).is_err() {
            tracing::trace!("the remembered restore is about to be started already");
        }
        self.give_turn(context);
        context.notify();
        let Some(session) = self.solution.read(context).session().cloned().filter(|_| restored != RestoredByBuild::Nothing) else {
            self.look_when_ready(context);
            return;
        };
        let was_missing = mem::take(&mut self.is_missing);
        // The build may have restored before the change.
        if mem::take(&mut self.is_changed_in_build) {
            self.look = Look::Due;
        } else if restored == RestoredByBuild::Solution {
            self.look = Look::Done;
        }
        let looking = context.background_spawn(async move {
            let projects = projects_to_restore(&session);
            let is_missing = restore_need(&projects).is_some();
            (is_missing, RestoredPackages::were_written_since(&projects, started_at), unread_projects(&session))
        });
        let opening = self.opening;
        let taking_in = context.spawn(async move |service, task_context| {
            let (is_missing, were_written, unread) = looking.await;
            let taken_in = service.update(task_context, |this, update_context| {
                if this.opening != opening {
                    return;
                }
                this.is_missing = is_missing;
                if were_written || (was_missing && !is_missing) {
                    this.load_again(opening, update_context);
                }
                this.follow_unread(opening, unread, update_context);
            });
            if taken_in.is_err() {
                tracing::debug!("a build ended after the build feature was gone");
            }
        });
        taking_in.detach();
        self.look_when_ready(context);
    }
}

/// Says in the status bar that the packages of `failed` could not be restored. An agent that may not read words about the project which the text names reads
/// one that names none (RESTORE-014, RESTORE-052).
fn show_failure(failed: &[FailedProject], app: &mut App) {
    let needs = if let [project] = failed { project.reading_needs(app) } else { ReadingNeeds::default() };
    if !needs.is_empty() {
        StatusMessage::set_with_command(app, failure_text(&[]), VIEW_ERROR_LIST);
    }
    StatusMessage::set_guarded_with_command(app, Guarded::new(failure_text(failed), needs), VIEW_ERROR_LIST);
}

/// Looks in the background at the packages of `session` as they are now.
fn look_at_packages(session: SolutionSession, app: &App) -> Task<RestoredPackages> {
    app.background_spawn(async move { RestoredPackages::of(&projects_to_restore(&session)) })
}

/// Adds restoring packages to `app`: it happens by itself after `solution` was opened with packages missing, once its tree and the active one of `documents`
/// are there, and by command. The processes run as `options` say and write to `writers`. The settings it follows are registered already.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already.
pub(crate) fn register_restore(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    options: BuildOptions,
    writers: BuildWriters,
) -> Result<Entity<RestoreService>, RegistrationError> {
    let service = app.new(|context| RestoreService::new(solution, documents, options, writers, context));
    RestoreService::register_commands(&service, app)?;
    RestoreService::register_status_bar(&service, app)?;
    RestoreService::register_state(&service, app).map_err(|id| RegistrationError::DuplicateState { id })?;
    set_package_turns(app, Rc::new(RestoreTurns::new(service.clone())));
    let finished = service.clone();
    let finish = Rc::new(move |finish_app: &mut App| finished.update(finish_app, RestoreService::finish_restores));
    register_exit_work(app, ExitWork { name: PACKAGES, limit: EXIT_PATIENCE, finish })?;
    Ok(service)
}
