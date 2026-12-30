//! The [`BuildService`] type, and [`register_build`], which adds the feature to an application.

use std::{
    collections::VecDeque,
    num::NonZeroU32,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use async_channel::Sender;
use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use parking_lot::Mutex;
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_host_protocol::{BuildSolutionRequest, BuildTask, RequestId, RestoreChoice};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, CommandEnablement, DebugService, DockingService, DocumentWell, Evaluations, ExitWork, FileAccess, FileSentences,
    GroupPlace, OutputService, RUN_PROGRAMS, RegistrationError, SavePurpose, SettingsRegistry, SolutionBuildEvent, SolutionBuilds, SolutionService, StatePart,
    StateRegistry, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, TaskbarButton, WindowActivation, drop_in_background, register_exit_work,
    register_status_bar_group, save_changed_documents_before_work,
};
use rustide_workspace::{EvaluationClearance, EvaluationWork, OutputText, SolutionSession};
use serde_json::{Value, json};

use crate::{
    BuildOptions,
    build_commands::{
        BUILD_PROJECT, BUILD_SOLUTION, CANCEL, CLEAN_PROJECT, CLEAN_SOLUTION, PACK, PROJECTS_ARGUMENT, PROJECTS_PARAMETERS, REBUILD_PROJECT, REBUILD_SOLUTION,
    },
    build_ending::BuildEnding,
    build_job::BuildJob,
    build_menu::{RUNS_PROGRAMS, register_build_menu},
    build_record::BuildRecord,
    build_reporter::{BuildReporter, BuildWriters, publish_entries},
    build_run::{BuildRun, EndOnDrop},
    build_state::BuildState,
    build_status_bar::{status_command, status_items, status_text},
    build_task_words::task_name,
    build_taskbar::taskbar_progress,
    build_windows::{BuildWindows, SHOW_ERROR_LIST_ON_FAILURE, SHOW_OUTPUT_WINDOW_ON_START},
    chosen_projects::{current_project, named_projects},
    configuration_service::{self, ConfigurationService},
    console_service::register_consoles,
    console_windows::ConsoleWindows,
    current_call_service::follow_current_frame,
    debug_menu::register_debug_menu,
    debugger_options::register_debugger_settings,
    debugger_options_page::register_debugger_page,
    front_on_pause::register_front_on_pause,
    maximum_parallel_projects::MAXIMUM_PARALLEL_PROJECTS,
    next_statement_service::register_next_statement,
    project_record::project_name,
    restore_lines::RESTORING,
    restore_options::{choice_of_build, register_restore_options},
    restore_service::{PACKAGES, RestoreService, register_restore},
    restored_by_build::RestoredByBuild,
    session_arrangement::follow_sessions,
    start_service::{ProgramRunners, register_starts},
};

/// The name of the output and of the source of entries that builds write to.
const SOURCE_NAME: &str = "Build";

/// The number of the one request that each process gets.
const REQUEST_ID: RequestId = RequestId::new(1);

/// How many batches of output can be on their way before the process that builds waits: 16. One has up to 1,000 lines, so a thread that gets no time for a
/// moment does not slow the build down, and what is on its way stays small.
const MAXIMUM_PENDING_BATCH_COUNT: NonZeroU32 = NonZeroU32::MIN.saturating_add(15);

/// The identifier of a build on the taskbar button, which shows one at a time.
const TASKBAR_ID: &str = "build";

/// How long changes of the running build are collected before they are shown: about a frame (BUILDBASE-030).
pub(crate) const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// How often the running time in the status bar changes (BUILD-053).
const STATUS_INTERVAL: Duration = Duration::from_secs(1);

/// How many ended builds the state `build.status` lists (BUILD-070).
const RECENT_BUILD_COUNT: usize = 20;

/// How long Rustide waits for builds when it exits: longer than a cancelled build gets to end by itself, because ending it by force takes a moment
/// (EXITING-011).
pub(crate) const EXIT_PATIENCE: Duration = Duration::from_secs(8);

/// The builds of the open solution, of which one runs at a time (BUILD-030).
///
/// It starts, cancels and forgets builds, and tells its observers when one changes, at most once a frame. Everything that grows with a build, its output, its
/// entries and its projects, is taken over on the threads of [`BuildRun`].
#[derive(Debug)]
pub(crate) struct BuildService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The tool windows, of which a build brings two forward.
    docking: Entity<DockingService>,
    /// What restores the packages, for which a build waits (RESTORE-020).
    restore: Entity<RestoreService>,
    /// How builds are run.
    options: BuildOptions,
    /// The output.
    output: OutputText,
    /// Where the builds write to.
    reporter: Arc<Mutex<BuildReporter>>,
    /// Tells that a build changed.
    changes: Sender<()>,
    /// The number of the last build.
    last_number: u64,
    /// The running or last build.
    current: Option<ActiveBuild>,
    /// Builds of solutions that were closed, which are being ended while the next one runs.
    stopping: Vec<ActiveBuild>,
    /// The builds before the current one, the newest first.
    earlier: VecDeque<Arc<BuildRecord>>,
    /// Those that wait until no build runs. Each channel closes then.
    idle_waiters: Vec<Sender<()>>,
    /// Tells the observers about changes.
    _following: Task<()>,
    /// Publishes new entries.
    _publishing: Task<()>,
    /// The subscriptions to the solution and to the end of Rustide.
    _subscriptions: Vec<Subscription>,
}

/// What the process of a build will be asked, and for whom.
#[derive(Debug)]
struct WaitingBuild {
    /// The request.
    request: BuildSolutionRequest,
    /// What allowed the build when it was asked for.
    clearance: EvaluationClearance,
    /// On whose behalf it goes on. An agent is asked again for what it needs right before the build starts (RESTORE-049).
    origin: CommandOrigin,
}

/// A build and what runs for it.
#[derive(Debug)]
struct ActiveBuild {
    /// What is known of it.
    record: Arc<BuildRecord>,
    /// How it treats the windows.
    windows: BuildWindows,
    /// What its process will be asked, while the build waits for a restore of the packages or for a feature ([`SolutionBuilds::delay`]).
    waiting: Option<WaitingBuild>,
    /// Whether one of them was at work when its files were saved, so that it had to wait.
    has_waited: bool,
    /// Whose packages its process was asked to restore too.
    restored: RestoredByBuild,
    /// Its process, from the moment when the changed files are saved until the build has ended.
    run: Option<EndOnDrop>,
    /// Ends it by force when it was cancelled and has not ended in time.
    limit: Option<Task<()>>,
    /// Shows the running time.
    clock: Option<Task<()>>,
    /// What the status bar was last told of it.
    shown_text: Option<String>,
    /// Whether the status bar was told how it ended, after which the next message replaces that (BUILD-053).
    is_end_shown: bool,
}

impl ActiveBuild {
    /// Creates the build of `record`, which has no process yet, treats the windows as `windows` says and whose running time is shown by `clock`.
    const fn new(record: Arc<BuildRecord>, windows: BuildWindows, clock: Task<()>) -> Self {
        Self {
            record,
            windows,
            waiting: None,
            has_waited: false,
            restored: RestoredByBuild::Nothing,
            run: None,
            limit: None,
            clock: Some(clock),
            shown_text: None,
            is_end_shown: false,
        }
    }

    /// Returns whether the build runs and may be shown: its solution is still open.
    fn is_shown_running(&self) -> bool {
        self.record.state().is_running() && !self.record.is_abandoned()
    }
}

impl BuildService {
    /// Creates the service for the builds of `solution`, which save `documents` first, wait for `restore`, show windows of `docking`, run as `options` say and
    /// write to `writers`.
    fn new(
        (solution, documents): (&Entity<SolutionService>, &Entity<DocumentWell>),
        docking: &Entity<DockingService>,
        restore: Entity<RestoreService>,
        options: BuildOptions,
        writers: BuildWriters,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let (changes, signals) = async_channel::bounded(1);
        let BuildWriters { output, reporter, unpublished } = writers;
        let reporter = Arc::new(Mutex::new(reporter));
        let builds = SolutionBuilds::global(context);
        let subscriptions = vec![
            context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
            // A feature that holds builds off, or lets them go on, changes whether a build can start, and one that waits may go on.
            context.observe(&builds, |this, _, observer_context| {
                this.go_on_after_waiting(observer_context);
                observer_context.notify();
            }),
            context.observe(&restore, |this, _, observer_context| this.go_on_after_waiting(observer_context)),
            WindowActivation::observe(context, Self::take_failure_off_taskbar),
            // No build runs on after Rustide (BUILD-043), whatever `finish_builds` has reached by now. gpui waits only a moment here, so the processes are
            // ended by force.
            context.on_app_quit(|this, _| {
                this.end_everything();
                async {}
            }),
        ];
        let publishing = publish_entries(Arc::clone(&reporter), unpublished, context.background_executor().clone());
        Self {
            solution: solution.clone(),
            documents: documents.clone(),
            docking: docking.clone(),
            restore,
            options,
            output,
            reporter,
            changes,
            last_number: 0,
            current: None,
            stopping: Vec::new(),
            earlier: VecDeque::new(),
            idle_waiters: Vec::new(),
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
        let build = Command::new(BUILD_SOLUTION, "Build Solution").with_shortcut("F6").with_more_shortcuts(&["Ctrl+Shift+B"]).with_icon("build");
        let solution_commands = [
            (build, BuildTask::Build),
            (Command::new(REBUILD_SOLUTION, "Rebuild Solution"), BuildTask::Rebuild),
            (Command::new(CLEAN_SOLUTION, "Clean Solution"), BuildTask::Clean),
        ];
        for (command, task) in solution_commands {
            let owner = service.clone();
            let handler = move |_: &CommandArguments, handler_app: &mut App| {
                owner.update(handler_app, |this, context| this.build_after(BuildJob::of_solution(task), Self::save_files, context))
            };
            let id = command.id;
            CommandDispatcher::register_starting(app, command.with_agent_access(RUNS_PROGRAMS), Rc::new(handler))?;
            CommandDispatcher::set_enablement(app, id, Self::build_enablement(service));
            Self::follow_rules_of_builds(service, id, app);
        }
        Self::register_project_commands(service, app)?;
        let cancelled = service.clone();
        let cancel = Rc::new(move |_: &_, handler_app: &mut App| cancelled.update(handler_app, Self::cancel));
        CommandDispatcher::register(app, Command::new(CANCEL, "Cancel").with_shortcut("Ctrl+Break").with_icon("cancel-build"), Some(cancel))?;
        let running = service.clone();
        CommandDispatcher::set_enablement(app, CANCEL, Rc::new(move |enabled_app| running.read(enabled_app).can_cancel()));
        let listed = service.clone();
        CommandDispatcher::set_visibility(app, CANCEL, Rc::new(move |visible_app| listed.read(visible_app).shown_running().is_some()));
        Ok(())
    }

    /// Registers the commands that act on projects, whose labels name the one that they would act on (BUILD-003).
    fn register_project_commands(service: &Entity<Self>, app: &mut App) -> Result<(), CommandError> {
        let project_commands = [
            (Command::new(BUILD_PROJECT, "Build Selection").with_shortcut("Shift+F6").with_icon("build"), BuildTask::Build),
            (Command::new(REBUILD_PROJECT, "Rebuild Selection"), BuildTask::Rebuild),
            (Command::new(CLEAN_PROJECT, "Clean Selection"), BuildTask::Clean),
            (Command::new(PACK, "Pack Selection"), BuildTask::Pack),
        ];
        for (command, task) in project_commands {
            let built = service.clone();
            let handler = move |arguments: &CommandArguments, handler_app: &mut App| {
                let projects = built.read(handler_app).projects_to_build(arguments.get(PROJECTS_ARGUMENT), handler_app)?;
                built.update(handler_app, |this, context| this.build_after(BuildJob::of_projects(task, projects), Self::save_files, context))
            };
            let id = command.id;
            CommandDispatcher::register_starting(app, command.with_parameters(PROJECTS_PARAMETERS).with_agent_access(RUNS_PROGRAMS), Rc::new(handler))?;
            let asked = service.clone();
            let is_enabled = move |enabled_app: &App| {
                let this = asked.read(enabled_app);
                this.can_build(enabled_app) && this.named_project(enabled_app).is_some()
            };
            CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
            let named = service.clone();
            let label = move |labelled_app: &App| {
                let project = named.read(labelled_app).named_project(labelled_app);
                let name = project.map_or_else(|| "Selection".to_owned(), |path| project_name(&path.to_string_lossy()));
                format!("{} {name}", task_name(task)).into()
            };
            CommandDispatcher::set_label(app, id, Rc::new(label));
            Self::follow_rules_of_builds(service, id, app);
        }
        let packed = service.clone();
        CommandDispatcher::set_visibility(app, PACK, Rc::new(move |visible_app| packed.read(visible_app).named_project(visible_app).is_some()));
        Ok(())
    }

    /// Makes the command `id`, which starts a build of `service`, need from agents what every build needs, and say why no build can start now.
    fn follow_rules_of_builds(service: &Entity<Self>, id: CommandId, app: &mut App) {
        let needs = Rc::new(|_: &CommandArguments, asked_app: &App| Ok(Evaluations::further_needs(asked_app, EvaluationWork::Build)));
        CommandDispatcher::set_further_agent_needs(app, id, needs);
        let checked = service.clone();
        CommandDispatcher::set_run_check(app, id, Rc::new(move |checked_app| checked.read(checked_app).check_may_build(checked_app)));
    }

    /// Returns the project that the rows for one project name (BUILD-003).
    fn named_project(&self, app: &App) -> Option<PathBuf> {
        current_project(self.solution.read(app), self.documents.read(app), app)
    }

    /// Returns the projects that `argument` names, or without one the project that the rows name (BUILD-072).
    fn projects_to_build(&self, argument: Option<&str>, app: &App) -> Result<Vec<PathBuf>, String> {
        if let Some(named) = argument {
            return named_projects(named, self.solution.read(app), app);
        }
        let project = self.named_project(app).ok_or_else(|| "No project is selected.".to_owned())?;
        FileAccess::now(app).check(&project, None)?;
        Ok(vec![project])
    }

    /// Returns what says whether a build of `service` could start (BUILD-004).
    fn build_enablement(service: &Entity<Self>) -> CommandEnablement {
        let asked = service.clone();
        Rc::new(move |app| asked.read(app).can_build(app))
    }

    /// Adds the progress bar and the cross to the status bar, in the place for what runs (BUILD-054).
    fn register_status_bar(service: &Entity<Self>, app: &mut App) -> Result<(), RegistrationError> {
        let shown = service.clone();
        let items = Rc::new(move |drawn_app: &App| shown.read(drawn_app).status_items());
        register_status_bar_group(app, StatusBarGroup { id: "build.running", side: StatusBarSide::Running, place: GroupPlace::new(100), items })
    }

    /// Registers the states.
    fn register_states(service: &Entity<Self>, app: &mut App) -> Result<(), &'static str> {
        let shown = service.clone();
        StateRegistry::register(
            app,
            "build.status",
            "Whether a build runs; the running or last build with its number, kind (build, rebuild, clean or pack), scope (solution, or the paths of the projects asked for), configuration, platform, state (running, cancelling, succeeded, failed, cancelled, or notStarted with the reason), start, duration, the numbers of its projects by result, of errors and of warnings, and the project started last; and the last 20 builds that ended, the newest first.",
            Rc::new(move |reader_app| shown.read(reader_app).status(&FileAccess::now(reader_app))),
        )?;
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            "build.projects",
            "The projects of the running or last build that were heard of so far, in the order of their numbers: those from firstProject on out of projectCount, each with its number, name, path, configuration, platform, result (running, succeeded, failed, upToDate or skipped) and duration; and the number of the build.",
            Rc::new(move |reader_app, part| listed.read(reader_app).projects(part)),
        )
    }

    /// Returns whether a solution is open, no build of it runs and no program is being debugged (BUILD-004).
    fn can_build(&self, app: &App) -> bool {
        self.solution.read(app).session().is_some() && self.check_may_build(app).is_ok()
    }

    /// Returns what keeps a build from starting: a build that runs (BUILD-030), a debugging session, during which nothing is built
    /// (specs/debugger/running-and-stepping.md, edge cases), or a feature that uses the built files and holds builds off meanwhile, with its reason
    /// ([`SolutionBuilds::held_for`]).
    pub(crate) fn check_may_build(&self, app: &App) -> Result<(), String> {
        self.check_no_build_runs()?;
        if DebugService::phase(app).is_session() {
            return Err("A program is being debugged, so nothing can be built until the debugging session has ended.".to_owned());
        }
        Self::check_not_held(app)
    }

    /// Returns what would keep a build from starting if there were no debugging session, for what ends the session before it builds (DEBUGRUN-124).
    pub(crate) fn check_may_build_after_session(&self, app: &App) -> Result<(), String> {
        self.check_no_build_runs()?;
        Self::check_not_held(app)
    }

    /// Returns the reason of the feature that holds builds off, if one does.
    fn check_not_held(app: &App) -> Result<(), String> {
        SolutionBuilds::held_for(app).map_or(Ok(()), |reason| Err(reason.to_owned()))
    }

    /// Returns what keeps a build from starting: the build that runs (BUILD-030), though not that of a solution that was closed.
    fn check_no_build_runs(&self) -> Result<(), String> {
        if let Some(build) = self.shown_running() {
            return Err(format!("Build {} is still running.", build.record.number()));
        }
        Ok(())
    }

    /// Returns the build that runs, unless its solution was closed.
    fn shown_running(&self) -> Option<&ActiveBuild> {
        self.current.as_ref().filter(|build| build.is_shown_running())
    }

    /// Returns what the status bar shows beside its text: something only while a build runs.
    fn status_items(&self) -> Vec<StatusBarItem> {
        // While a build waits for a restore, the bar and the cross are those of the restore.
        self.shown_running().filter(|build| build.waiting.is_none()).map_or_default(|build| status_items(&build.record.shown_build()))
    }

    /// Returns whether a build of the open solution runs, which disables the configuration boxes and start controls (BUILD-031).
    pub(crate) fn is_running(&self) -> bool {
        self.shown_running().is_some()
    }

    /// Returns whether a build runs that is not being cancelled yet.
    fn can_cancel(&self) -> bool {
        self.current.as_ref().is_some_and(|build| build.record.state().can_be_cancelled())
    }

    /// Returns the state of the build `number`, and why it could not begin if so, while that is the running or last build or one of those kept before it.
    pub(crate) fn state_of(&self, number: u64) -> Option<(BuildState, Option<FileSentences>)> {
        let current = self.current.as_ref().map(|build| &build.record);
        current.into_iter().chain(&self.earlier).find(|record| record.number() == number).map(|record| (record.state(), record.reason()))
    }

    /// Starts to build the solution, once the changed files are saved, and returns the number of the build (BUILD-010, BUILD-020).
    pub(crate) fn build_solution(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.build_after(BuildJob::default(), Self::save_files, context)
    }

    /// Starts to build the solution as [`Self::build_solution`] does, but does not save again what [`Self::save_files`] has just saved (DEBUGRUN-124).
    pub(crate) fn build_saved_solution(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.build_after(BuildJob::default(), |_, saved_context| Task::ready(Ok(CommandDispatcher::origin(saved_context))), context)
    }

    /// Starts saving the changed files before a build (BUILD-020), and asks first when another program has changed one of them. The task ends with the one on
    /// whose behalf the build goes on, which is the agent that has answered a person's question (BUILD-074), or with why not all of them were saved
    /// (BUILD-021).
    pub(crate) fn save_files(&mut self, context: &mut Context<'_, Self>) -> Task<Result<CommandOrigin, FileSentences>> {
        save_changed_documents_before_work(&self.documents, SavePurpose::before(check_may_run_programs), context)
    }

    /// Starts to do `job` once the files are saved, which `save` starts, and returns the number of the build.
    fn build_after(
        &mut self,
        job: BuildJob,
        save: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Task<Result<CommandOrigin, FileSentences>>,
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        self.check_may_build(context)?;
        let Some(solution_path) = self.solution.read(context).session().map(|session| session.solution().path().to_path_buf()) else {
            return Err("There is no solution to build.".to_owned());
        };
        // Asked again once the files are saved. What may not be built now is not even saved for it.
        Evaluations::clear(context, EvaluationWork::Build).map(drop)?;
        self.last_number = self.last_number.saturating_add(1);
        // What the settings say now holds for this build, also when they change while it saves the files or waits (RESTORE-031).
        // Deleting files needs no packages (BUILD-014).
        let restore = if job.task() == BuildTask::Clean { RestoreChoice::LeaveOut } else { choice_of_build(context) };
        let project_paths = job.project_paths().map(|paths| paths.iter().map(|path| path.to_string_lossy().into_owned()).collect());
        let request = BuildSolutionRequest { task: job.task(), project_paths, ..build_request(&solution_path, restore, context) };
        let record = Arc::new(BuildRecord::new(self.last_number, solution_path, self.changes.clone()).doing(job).waiting());
        self.retire_current(context);
        let clock = Self::show_running_time(Arc::clone(&record), context);
        self.current = Some(ActiveBuild::new(Arc::clone(&record), BuildWindows::of_started_build(context), clock));
        self.restore.update(context, RestoreService::build_started);
        SolutionBuilds::report(context, SolutionBuildEvent::Started { number: self.last_number });
        self.show_status(true, context);
        let saving = save(self, context);
        // This goes on when the build is cancelled, so that no file is left half saved.
        let starting = context.spawn(async move |service, task_context| {
            let saved = saving.await;
            if service.update(task_context, |this, update_context| this.begin(&record, request, saved, update_context)).is_err() {
                tracing::debug!("the files for a build were saved after the build feature was gone");
            }
        });
        starting.detach();
        context.notify();
        Ok(self.last_number)
    }

    /// Goes on with the build of `record` after the changed files were saved, on behalf of the one that `saved` names, unless it was cancelled meanwhile. When
    /// one could not be saved, the build does not start, and what is shown of the last one stays (BUILD-021). The same holds when that one may not build any
    /// more, which is asked right before the process starts (MCPOPTIONS-066).
    fn begin(
        &mut self,
        record: &Arc<BuildRecord>,
        request: BuildSolutionRequest,
        saved: Result<CommandOrigin, FileSentences>,
        context: &mut Context<'_, Self>,
    ) {
        if record.state() != BuildState::Waiting {
            return;
        }
        let Some(build) = self.current.as_mut().filter(|build| build.record.number() == record.number()) else { return };
        // What was saved for the build is part of what a person builds, and is accepted by that.
        let saved = saved.inspect_err(|reason| SolutionBuilds::note_not_started(context, record.number(), reason.clone()));
        let cleared = saved.and_then(|origin| {
            SolutionBuilds::go_on_for(context, record.number(), origin);
            Evaluations::clear_for(context, origin, EvaluationWork::Build).map(|clearance| (clearance, origin)).map_err(FileSentences::from)
        });
        let (clearance, origin) = match cleared {
            Ok(allowed) => allowed,
            Err(reason) => {
                StatusMessage::set_about_files(context, reason.clone());
                record.refuse(reason);
                self.show_status(false, context);
                return;
            }
        };
        record.begin();
        // What an agent writes while it waits is not accepted any more.
        build.waiting = Some(WaitingBuild { request, clearance, origin });
        build.has_waited = self.restore.read(context).is_busy();
        // Saving may have left a message of its own.
        self.show_status(true, context);
        context.notify();
        self.go_on_after_waiting(context);
    }

    /// Asks the process of a build whose files are saved to build, once no feature lets builds wait any more (COVERAGE-011) and no restore of the packages
    /// runs. After a restore that succeeded and knew the solution as it is now there is nothing left to restore (RESTORE-020, RESTORE-054). A build that does
    /// not restore lets a remembered restore go first (RESTORE-045), and an agent's build lets one go first that a person has asked for. One that only cleans
    /// needs no packages, so that restore follows it. A build of an agent that waited and lacks something by now ends as failed, without a process
    /// (RESTORE-049).
    fn go_on_after_waiting(&mut self, context: &mut Context<'_, Self>) {
        if SolutionBuilds::delayed_for(context).is_some() {
            if let Some(build) = self.current.as_mut().filter(|build| build.waiting.is_some()) {
                build.has_waited = true;
            }
            return;
        }
        let restore = self.restore.read(context);
        let (is_restoring, is_restored) = (restore.is_busy(), restore.has_restored_everything(context));
        let Some(build) = self.current.as_mut().filter(|_| !is_restoring) else { return };
        let Some(waiting) = build.waiting.take().filter(|_| build.record.state() == BuildState::Running) else { return };
        let choice = if build.has_waited && is_restored { RestoreChoice::LeaveOut } else { waiting.request.restore };
        let is_for_agent = matches!(waiting.origin, CommandOrigin::Agent(_));
        let needs_packages = build.record.job().task() != BuildTask::Clean;
        let goes_first = needs_packages
            && self.restore.update(context, |service, service_context| match choice {
                RestoreChoice::LeaveOut => service.start_later(service_context),
                RestoreChoice::Run | RestoreChoice::Only => is_for_agent && service.start_later_for_person(service_context),
            });
        if goes_first {
            build.waiting = Some(waiting);
            build.has_waited = true;
            self.show_status(true, context);
            return;
        }
        let WaitingBuild { mut request, clearance, origin } = waiting;
        request.restore = choice;
        let cleared = if build.has_waited { Evaluations::clear_waiting(context, origin, clearance, EvaluationWork::Build) } else { Ok(clearance) };
        if cleared.is_ok() && request.restore == RestoreChoice::Run {
            let chosen = build.record.job().project_paths().map(<[PathBuf]>::to_vec);
            build.restored = if chosen.is_some() { RestoredByBuild::ChosenProjects } else { RestoredByBuild::Solution };
            self.restore.update(context, |service, service_context| match chosen {
                Some(projects) => service.build_restores_projects(projects, service_context),
                None => service.build_restores(service_context),
            });
        }
        drop_in_background(self.output.clear(), context);
        OutputService::choose(context, SOURCE_NAME);
        build.windows.show_output_window(&self.docking, context);
        let (record, reporter) = (Arc::clone(&build.record), Arc::clone(&self.reporter));
        match cleared {
            Ok(allowed) => build.run = Some(EndOnDrop::new(BuildRun::start(record, reporter, request, allowed, Arc::clone(&self.options.connect)))),
            Err(refusal) => context.background_spawn(async move { reporter.lock().refuse(&record, refusal) }).detach(),
        }
        self.show_status(true, context);
        context.notify();
    }

    /// Cancels the running build (BUILD-040 to BUILD-042).
    fn cancel(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(build) = self.current.as_mut().filter(|build| build.record.start_cancelling()) else {
            return Err("No build is running that could be cancelled.".to_owned());
        };
        if let Some(handle) = &build.run {
            let run = Arc::clone(handle.run());
            run.cancel();
            let limit = context.background_executor().timer(self.options.cancel_limit);
            build.limit = Some(context.background_spawn(async move {
                limit.await;
                run.end_by_force();
            }));
        } else {
            // The files are still being saved, or it waits for the packages or a feature, and nothing else has happened yet.
            build.waiting = None;
            build.record.finish(&build.record.outcome(&BuildEnding::Cancelled));
        }
        self.show_status(true, context);
        context.notify();
        Ok(())
    }

    /// Cancels the running build, and returns what is ready once neither it nor one of a closed solution runs any more. Rustide waits for it when it exits
    /// (BUILD-043). A build that is being cancelled already gets no more time by this.
    fn finish_builds(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        if let Err(reason) = self.cancel(context) {
            tracing::debug!(reason, "no build has to be cancelled before Rustide ends");
        }
        let (waiter, idle) = async_channel::bounded::<()>(1);
        self.idle_waiters.push(waiter);
        self.release_waiters();
        context.background_spawn(async move {
            let _closed = idle.recv().await;
            Ok(())
        })
    }

    /// Lets those go on that wait until no build runs, if so.
    fn release_waiters(&mut self) {
        if !self.current.iter().chain(&self.stopping).any(|build| build.record.state().is_running()) {
            self.idle_waiters.clear();
        }
    }

    /// Returns what shows the running time of the build of `record` from now on, each second.
    fn show_running_time(record: Arc<BuildRecord>, context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |service, task_context| {
            loop {
                let since_last_second = Duration::from_nanos(record.shown_build().duration.subsec_nanos().into());
                task_context.background_executor().timer(STATUS_INTERVAL.saturating_sub(since_last_second)).await;
                if service.update(task_context, |this, update_context| this.show_status(true, update_context)).is_err() {
                    return;
                }
            }
        })
    }

    /// Says in the status bar and on the taskbar button how the current build goes, and once how it ended, when the Error List comes forward too if it failed
    /// (BUILD-051, BUILD-053, BUILD-055).
    ///
    /// A text that was said already is said again only when that `is_due`, at least once a second. So a message of another feature can be read for a moment,
    /// and gives way then.
    fn show_status(&mut self, is_due: bool, context: &mut Context<'_, Self>) {
        let waiting_text = SolutionBuilds::delayed_for(context).unwrap_or(RESTORING);
        let Some(build) = self.current.as_mut().filter(|build| !build.is_end_shown && !build.record.is_abandoned()) else { return };
        // The status bar and the button show the same moment, so that a build which ends right now is not taken for a running one by one of them.
        let shown = build.record.shown_build();
        let is_seen = WindowActivation::is_any_active(context) || context.windows().is_empty();
        TaskbarButton::show(context, TASKBAR_ID, taskbar_progress(&shown, is_seen));
        let is_waiting = build.waiting.is_some() && shown.state == BuildState::Running;
        if let Some(text) = if is_waiting { Some(waiting_text.to_owned()) } else { status_text(&shown) } {
            let is_replaced = is_due && StatusMessage::text(context).as_ref() != text;
            if is_replaced || build.shown_text.as_ref() != Some(&text) {
                StatusMessage::set_with_command(context, text.clone(), status_command(shown.state));
                build.shown_text = Some(text);
            }
        }
        if !shown.state.is_running() {
            build.is_end_shown = true;
            build.clock = None;
            let ended = SolutionBuildEvent::Ended {
                number: build.record.number(),
                has_succeeded: shown.state == BuildState::Succeeded,
                rebuilt_project_paths: build.record.rebuilt_project_paths(),
            };
            if shown.state == BuildState::Failed {
                build.windows.show_error_list(&self.docking, context);
            }
            // This is the one place that sees each build of an open solution end, and sees it once.
            let restored = build.restored;
            self.restore.update(context, |service, service_context| service.build_ended(restored, shown.state, service_context));
            SolutionBuilds::report(context, ended);
        }
    }

    /// Shows nothing on the taskbar button any more of a build that has failed, because the user works in Rustide again (BUILD-055).
    fn take_failure_off_taskbar(&mut self, context: &mut Context<'_, Self>) {
        if self.shown_running().is_none() {
            TaskbarButton::show(context, TASKBAR_ID, None);
        }
    }

    /// Cancels the running build when its solution was closed, and shows nothing of it any more (BUILD-043). One that has ended leaves the taskbar button.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let Some(record) = self.current.as_ref().map(|build| Arc::clone(&build.record)) else { return };
        let open_path = self.solution.read(context).session().map(|session| session.solution().path());
        if record.is_abandoned() || open_path == Some(record.solution_path()) {
            return;
        }
        TaskbarButton::show(context, TASKBAR_ID, None);
        if !record.state().is_running() {
            return;
        }
        record.abandon();
        if let Some(build) = &mut self.current {
            build.clock = None;
        }
        if let Err(reason) = self.cancel(context) {
            tracing::debug!(reason, "the build of the closed solution was being cancelled already");
        }
        // The output and the Error List were emptied before this was told, so something may have been written in between.
        let reporter = Arc::clone(&self.reporter);
        context.background_spawn(async move { reporter.lock().withdraw(&record) }).detach();
    }

    /// Makes room for the next build.
    fn retire_current(&mut self, context: &mut Context<'_, Self>) {
        let Some(build) = self.current.take() else { return };
        drop_in_background(build.record.forget_projects(), context);
        self.earlier.push_front(Arc::clone(&build.record));
        self.earlier.truncate(RECENT_BUILD_COUNT);
        if build.record.state().is_running() {
            self.stopping.push(build);
        }
    }

    /// Shows what changed, and lets go of the processes of builds that have ended.
    fn take_over(&mut self, context: &mut Context<'_, Self>) {
        self.stopping.retain(|build| build.record.state().is_running());
        if let Some(build) = self.current.as_mut().filter(|build| !build.record.state().is_running()) {
            build.run = None;
            build.limit = None;
        }
        self.release_waiters();
        self.show_status(false, context);
        context.notify();
    }

    /// Ends every process at once, because Rustide exits.
    fn end_everything(&mut self) {
        for build in self.current.iter_mut().chain(&mut self.stopping) {
            build.record.abandon();
            build.record.start_cancelling();
            build.run = None;
        }
    }

    /// Returns the state `build.status` for somebody with `access` (BUILD-070).
    fn status(&self, access: &FileAccess) -> Value {
        let current = self.current.as_ref().map(|build| &build.record);
        let recent: Vec<Value> = current.into_iter().chain(&self.earlier).filter_map(|record| record.to_summary_json()).take(RECENT_BUILD_COUNT).collect();
        json!({
            "isRunning": current.is_some_and(|record| record.state().is_running()),
            "current": current.map(|record| record.to_status_json(access)),
            "recent": recent,
        })
    }

    /// Returns the state `build.projects` with the projects of `part` (BUILD-071).
    fn projects(&self, part: StatePart) -> Value {
        let current = self.current.as_ref().map(|build| &build.record);
        let (projects, project_count) = current.map_or_default(|record| record.projects_json(part));
        json!({
            "buildNumber": current.map(|record| record.number()),
            "projects": projects,
            "firstProject": part.start(),
            "projectCount": project_count,
        })
    }
}

/// Adds building to `app`: the commands that build, rebuild and clean the solution open in `solution` or projects in it, make packages of these, and cancel
/// that, the rows of the Build menu, the states that say how it goes, what the status bar shows of it, the output and the source of entries named "Build", and
/// the settings. The changed ones of `documents` are saved before each build. Builds run as `options` say, each in a process of its own, of which none is left
/// when the build or Rustide ends.
///
/// It also restores the packages of the solution, by itself when some are missing after it was opened, and with the command `packages.restore`; this brings an
/// output and a source of entries named "Packages", the state `packages.restore`, two settings and their page in the options window.
///
/// It also adds the debug toolbar: the configuration and platform of the solution, its startup item, and Start Without Debugging, which builds the
/// solution and then starts the startup project as `options` say, as a process that runs on by itself. While a program is paused under the debugger, the
/// statement that it runs next is shown and marked in `documents`, and so is the call of another frame that is made the current one. The state
/// `debug.next-statement` tells where the program is, and Rustide comes to the front when it pauses, if the setting says so. The page Debugging > General of
/// the options window has the options of a session. A console program under the debugger gets a console window, when `options` or
/// [`use_console_windows`](crate::use_console_windows) say what opens it, and the state `debug.console` tells what that shows. While there is a session, the tool windows of `docking` are in the arrangement `debugging`, which sessions
/// have for themselves.
///
/// A build brings the tool windows `output` and `error-list` of `docking` forward, and its text in the status bar runs `view.output` or `view.error-list`.
/// Other features bring those; without them everything else works.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_build(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    docking: &Entity<DockingService>,
    options: BuildOptions,
) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &MAXIMUM_PARALLEL_PROJECTS).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    for setting in [&SHOW_OUTPUT_WINDOW_ON_START, &SHOW_ERROR_LIST_ON_FAILURE] {
        SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    register_restore_options(app)?;
    let writers = BuildWriters::register(app, SOURCE_NAME)?;
    let writers_of_restores = BuildWriters::register(app, PACKAGES)?;
    let folder = options.configuration_folder.clone();
    let restore = register_restore(app, solution, documents, options.clone(), writers_of_restores)?;
    let service = app.new(|context| BuildService::new((solution, documents), docking, restore, options, writers, context));
    BuildService::register_commands(&service, app)?;
    register_build_menu(app, &BuildService::build_enablement(&service))?;
    BuildService::register_status_bar(&service, app)?;
    BuildService::register_states(&service, app).map_err(|id| RegistrationError::DuplicateState { id })?;
    let (starter, debugger, console_opener) = {
        let chosen = &service.read(app).options;
        (chosen.program_starter(), chosen.debugger_connector(), chosen.console_opener())
    };
    let configuration = configuration_service::register_configuration(app, solution, &service, folder)?;
    register_debugger_settings(app)?;
    let console_opener = console_opener.or_else(|| ConsoleWindows::of(app));
    let consoles = register_consoles(app, console_opener)?;
    register_starts(app, solution, &service, &configuration, ProgramRunners { starter, debugger, consoles })?;
    let next_statement = register_next_statement(app, documents)?;
    follow_current_frame(app, documents, next_statement);
    follow_sessions(app, docking);
    register_front_on_pause(app)?;
    register_debugger_page(app)?;
    register_debug_menu(app)?;
    let finish = Rc::new(move |finish_app: &mut App| service.update(finish_app, BuildService::finish_builds));
    register_exit_work(app, ExitWork { name: SOURCE_NAME, limit: EXIT_PATIENCE, finish })
}

/// Checks that the one who answers a question before a build may let the build go on, which runs programs: an agent needs the permission for that, and what its
/// own build would need now beside it (BUILD-074).
fn check_may_run_programs(app: &mut App) -> Result<(), String> {
    let mut needs = Evaluations::further_needs(app, EvaluationWork::Build);
    needs.insert(0, &RUN_PROGRAMS);
    AgentPermissions::check_going_on(app, &needs)
}

/// Returns the request to build the whole solution at `solution_path` in its active configuration and platform, or to restore its packages, as `restore` says.
pub(crate) fn build_request(solution_path: &Path, restore: RestoreChoice, app: &App) -> BuildSolutionRequest {
    let pair = ConfigurationService::main(app)
        .and_then(|service| service.read(app).model.as_ref().map(|model| (model.active_configuration.clone(), model.active_platform.clone())));
    let (configuration, platform) = pair.unzip();
    let session = SolutionService::main(app).and_then(|service| service.read(app).session()).filter(|session| session.solution().path() == solution_path);
    let unloaded = session.map_or_default(SolutionSession::unloaded_projects);
    BuildSolutionRequest {
        request_id: REQUEST_ID,
        solution_path: solution_path.to_string_lossy().into_owned(),
        configuration,
        platform,
        maximum_parallel_project_count: SettingsRegistry::get(app, &MAXIMUM_PARALLEL_PROJECTS).get(),
        maximum_pending_batch_count: MAXIMUM_PENDING_BATCH_COUNT,
        restore,
        task: BuildTask::Build,
        project_paths: None,
        unloaded_project_paths: unloaded.iter().map(|project| project.to_string_lossy().into_owned()).collect(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/build_service.rs"]
mod tests;
