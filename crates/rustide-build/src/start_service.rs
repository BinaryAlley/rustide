//! The [`StartService`] type: starting the startup project or the projects of a launch profile, without the debugger or under it (STARTBAR-020, STARTBAR-022,
//! STARTBAR-023, STARTBAR-043, DEBUGRUN-020, DEBUGRUN-077, DEBUGRUN-124, REFS-046, REFS-064).

use std::{
    collections::{BTreeMap, VecDeque},
    env,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
};

use async_channel::Sender;
use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::LaunchRequest;
use rustide_host_protocol::StartTarget;
use rustide_platform::is_same_path;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DebugProgress, DebugService, DebugServiceError, DebugStart, DebuggerStarter, DocumentEdits, DocumentEditsEvent,
    Evaluations, FileAccess, FileSentences, PlaceStarter, READ_PROGRAM_OUTPUT, RegistrationError, RunPlace, SettingsRegistry, SolutionBuilds, SolutionService,
    StateRegistry, StatusMessage, refresh_main_window_overlays, register_place_starter,
};
use rustide_workspace::{EvaluationWork, LateEnvironment, LaunchAction, LaunchSettings, LaunchSettingsError, ProjectState};
use serde_json::{Value, json};

use crate::{
    BuildService,
    build_options::DebuggerConnector,
    build_state::BuildState,
    chosen_projects::unloaded_text,
    configuration_service::ConfigurationService,
    console_service::ConsoleService,
    debug_commands::{START_WITHOUT_DEBUGGING, start_without_debugging_command},
    debugger_options::{MY_CODE_ONLY, STEP_OVER_PROPERTIES, environment_of_start},
    program_file::{check_command_exists, check_program_exists},
    program_start::{ProgramStart, ProgramStarter},
    session_commands::register_session_commands,
    start_run::StartRun,
    startup_candidate::StartupCandidate,
    waiting_place::WaitingPlace,
};

/// How many of the last starts the state lists (STARTBAR-043).
const RECENT_START_COUNT: usize = 20;

/// How a start runs its program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartKind {
    /// As a process of its own, which Rustide does not follow as a debugging session (STARTBAR-022).
    WithoutDebugger,
    /// Under the debugger, as a debugging session (DEBUGRUN-020).
    WithDebugger {
        /// Whether the program pauses at its first statement (DEBUGRUN-021).
        should_stop_at_entry: bool,
    },
}

/// What runs the programs that are started.
pub(crate) struct ProgramRunners {
    /// What starts the programs that run without the debugger.
    pub(crate) starter: ProgramStarter,
    /// What starts the debugger of a start that runs under it.
    pub(crate) debugger: DebuggerConnector,
    /// The console windows of the programs that run under the debugger.
    pub(crate) consoles: Entity<ConsoleService>,
}

/// The starts of the startup project: each builds the solution first and then starts the project's program, either as a process of its own, which
/// Rustide does not follow as a debugging session, or under the debugger (STARTBAR-006, STARTBAR-022, DEBUGRUN-020).
pub(crate) struct StartService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The builds, of which each start runs one.
    build: Entity<BuildService>,
    /// What knows the startup project.
    configuration: Entity<ConfigurationService>,
    /// What runs the programs.
    runners: ProgramRunners,
    /// The debugging session, which a start under the debugger begins.
    debug: Entity<DebugService>,
    /// The number of the last start.
    last_number: u64,
    /// The last starts, the newest first.
    starts: VecDeque<StartRecord>,
    /// What the last command to start has asked for.
    run: StartRun,
    /// The subscriptions to the builds, to the solution and to the debugging session.
    _subscriptions: Vec<Subscription>,
}

impl StartService {
    /// Creates the service that starts the startup project of `configuration`, after a build of `build`, with `runners`.
    fn new(
        solution: &Entity<SolutionService>,
        build: &Entity<BuildService>,
        configuration: &Entity<ConfigurationService>,
        runners: ProgramRunners,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let debug = DebugService::global(context);
        let subscriptions = vec![
            context.observe(build, |this, _, observer_context| this.follow_build(observer_context)),
            context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
            context.observe(&debug, |this, _, observer_context| this.follow_debugger(observer_context)),
        ];
        Self {
            solution: solution.clone(),
            build: build.clone(),
            configuration: configuration.clone(),
            runners,
            debug,
            last_number: 0,
            starts: VecDeque::new(),
            run: StartRun::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns whether the startup item can be started, with the debugger or without: the start controls can be used, which they cannot during a
    /// debugging session, there is a startup item, and no start waits (STARTBAR-006, DEBUGRUN-075).
    pub(crate) fn can_start(&self, app: &App) -> bool {
        let configuration = self.configuration.read(app);
        let has_item =
            if configuration.chosen_profile(app).is_some() { configuration.startup_problem(app).is_none() } else { configuration.startup_project().is_some() };
        has_item && configuration.can_use_debug_toolbar(app) && !self.is_starting()
    }

    /// Checks that what is chosen starts anything at all, so that a command that is disabled because of it says why (REFS-046).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that the chosen launch profile starts nothing.
    pub(crate) fn check_startup(&self, app: &App) -> Result<(), String> {
        self.configuration.read(app).startup_problem(app).map_or(Ok(()), Err)
    }

    /// Returns whether a start still waits for its build or for its program to start.
    pub(crate) fn is_starting(&self) -> bool {
        self.starts.iter().any(|start| start.state.is_waiting())
    }

    /// Returns how the program of the project at `project`, called `name`, is started, as it is known now (STARTBAR-015).
    ///
    /// # Errors
    ///
    /// Returns why the project cannot be started (STARTBAR-014).
    fn start_target_of(&self, project: &Path, name: &str, app: &App) -> Result<StartTarget, String> {
        let Some(session) = self.solution.read(app).session() else { return Err("There is no open solution.".to_owned()) };
        match session.project_state(project) {
            Some(ProjectState::Loaded(loaded)) => {
                loaded.start_target.clone().ok_or_else(|| format!("{name} cannot be started: it builds no program that runs by itself."))
            }
            Some(ProjectState::Loading) => Err(format!("{name} cannot be started yet: the project is still being loaded.")),
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) => Err(format!("{name} cannot be started: the project could not be loaded.")),
            Some(ProjectState::Unloaded) => Err(unloaded_text(project, "started")),
            None => Err(format!("{name} is not a project of the open solution.")),
        }
    }

    /// Builds the solution and starts the startup project, or the projects of the chosen launch profile, as `kind` says when the build has succeeded, and
    /// returns the number of the first start (STARTBAR-022, DEBUGRUN-020, REFS-064).
    ///
    /// # Errors
    ///
    /// Returns why nothing is built and nothing starts: there is no startup item, it cannot be started, a start still waits, or the build cannot start.
    pub(crate) fn start(&mut self, kind: StartKind, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.start_item(kind, None, context)
    }

    /// Builds the solution and starts the project whose file is at `project` as `kind` says when the build has succeeded, whatever the startup item is, and
    /// returns the number of the start (SECTX-045).
    ///
    /// # Errors
    ///
    /// Returns why nothing is built and nothing starts: a program is being debugged, the solution does not have the project, it cannot be started, a start
    /// still waits, or the build cannot start.
    pub(crate) fn start_project(&mut self, project: &Path, kind: StartKind, context: &mut Context<'_, Self>) -> Result<u64, String> {
        check_no_session(context)?;
        self.check_none_waits()?;
        let configuration = self.configuration.read(context);
        let Some(model) = &configuration.model else { return Err("There is no open solution.".to_owned()) };
        let known = configuration.startup_candidates.iter().find(|candidate| is_same_path(&candidate.path, project));
        let candidate = known.ok_or_else(|| format!("{} is not a project of the open solution.", project.display()))?;
        self.start_target_of(&candidate.path, &candidate.name, context)?;
        let (path, name) = (candidate.path.clone(), candidate.name.clone());
        let group = self.last_number.saturating_add(1);
        let item = StartItem { project: path, name, solution_path: model.solution_path.clone(), profile: None, group, position: 0 };
        self.build_and_start(vec![PlannedStart { item, kind, refusal: None }], None, context)
    }

    /// Checks that no start waits for its build or for its program to start.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, which one does.
    fn check_none_waits(&self) -> Result<(), String> {
        let waiting = self.starts.iter().find(|start| start.state.is_waiting());
        waiting.map_or(Ok(()), |start| Err(format!("Start {} has not started its program yet.", start.number)))
    }

    /// Starts the startup project under the debugger as [`Self::start`] does, and lets its program run to `place` (DEBUGRUN-120).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::start`] returns in the same cases.
    fn start_to(&mut self, place: &RunPlace, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.start_item(StartKind::WithDebugger { should_stop_at_entry: false }, Some(place), context)
    }

    /// Saves the changed files, and once all of them are saved ends the debugging session and starts the projects whose programs it has debugged again, as
    /// [`Self::start`] does, whichever is the startup item by now (DEBUGRUN-124). The others of their launch profile are started again too when their programs
    /// have ended (DEBUGRUN-160). Returns the number of the first new start. The session goes on when a file is not saved.
    ///
    /// # Errors
    ///
    /// Returns why the projects cannot be started again. Nothing is saved then, and the session goes on.
    pub(crate) fn restart(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let again = self.starts_again();
        let debugged: Vec<&StartItem> = again.iter().filter(|start| start.kind != StartKind::WithoutDebugger).map(|start| &start.item).collect();
        if debugged.is_empty() {
            return Err("The program that is debugged was not started by Start, so it cannot be started again.".to_owned());
        }
        self.check_may_restart(&debugged, context)?;
        let first = self.last_number.saturating_add(1);
        self.run = StartRun::default();
        let mut restarted = Vec::new();
        let mut detached = Vec::new();
        for StartAgain { earlier, detached_process, kind, item } in again {
            let number = self.add_start(item, kind, None, None, context);
            restarted.push((number, earlier));
            detached.extend(detached_process.map(|process_id| (number, process_id)));
        }
        let origin = CommandDispatcher::origin(context);
        let saving = self.build.update(context, BuildService::save_files);
        let clock = self.debug.read(context).processor_clock();
        context
            .spawn(async move |service, task_context| {
                let saved = saving.await;
                let still_running: Vec<u64> = if detached.is_empty() {
                    Vec::new()
                } else {
                    let is_running = move |(number, process_id): (u64, u32)| clock(process_id).map(|_| number);
                    task_context.background_spawn(async move { detached.into_iter().filter_map(is_running).collect() }).await
                };
                // An agent that has answered a question about the files is the one for whom the program is ended and started again (BUILD-074).
                let responsible = saved.as_ref().map_or(origin, |answering| *answering);
                let goes_on = CommandDispatcher::update_for(task_context, responsible, |app| {
                    service.update(app, |this, update_context| this.restart_saved(&restarted, &still_running, saved.map(drop), update_context))
                });
                if goes_on.is_err() {
                    tracing::debug!("the files were saved for a restart after the starts were gone");
                }
            })
            .detach();
        Ok(first)
    }

    /// Returns what Restart starts now, in the order of the launch profile: every debugged program of the session, also one that has ended, and of the others
    /// of the profile those that have ended, so that no program runs twice (DEBUGRUN-160). It is empty when the session was not begun by a start.
    fn starts_again(&self) -> Vec<StartAgain> {
        let Some(group) = self.starts.iter().find(|start| start.is_followed_by_debugger()).map(|start| start.item.group) else { return Vec::new() };
        let mut last: Vec<&StartRecord> = Vec::new();
        // The newest start of each project counts, but for one that came to nothing, which has left the program before it alone.
        for start in self.starts.iter().filter(|start| start.item.group == group && start.state.refusal().is_none()) {
            if last.iter().all(|newer| newer.item.position != start.item.position) {
                last.push(start);
            }
        }
        last.sort_by_key(|start| start.item.position);
        last.into_iter().filter_map(StartRecord::again).collect()
    }

    /// Returns whether a restart waits until the files are saved. The program that it will end is still debugged then.
    pub(crate) fn is_restarting(&self) -> bool {
        self.starts.iter().any(|start| start.state == StartState::Saving)
    }

    /// Checks what is known of the projects `items`, whose programs are debugged, before those are ended to start them again.
    ///
    /// # Errors
    ///
    /// Returns why one cannot be started again, or why nothing can be built.
    fn check_may_restart(&self, items: &[&StartItem], app: &mut App) -> Result<(), String> {
        for item in items {
            self.start_target_of(&item.project, &item.name, app)?;
        }
        self.build.read(app).check_may_build_after_session(app)?;
        // The session goes on when whoever is behind this may not start anything.
        Evaluations::clear(app, EvaluationWork::Run).map(drop)
    }

    /// Goes on with a restart after the files were saved, as `saved` says: ends the debugged programs that have not ended by themselves, and builds. Each start
    /// in `restarted` comes with the number of the one that it repeats. Those in `still_running` are not started, because the program that the debugger has let
    /// go of still runs. When a file was not saved, the programs are left as they are (DEBUGRUN-124, DEBUGRUN-160).
    fn restart_saved(&mut self, restarted: &[(u64, u64)], still_running: &[u64], saved: Result<(), FileSentences>, context: &mut Context<'_, Self>) {
        // The solution may have been closed meanwhile.
        let is_saving = |number: u64| self.starts.iter().any(|start| start.number == number && start.state == StartState::Saving);
        let waiting: Vec<(u64, u64)> = restarted.iter().copied().filter(|(number, _)| is_saving(*number)).collect();
        if waiting.is_empty() {
            return;
        }
        for number in still_running {
            self.run.debugged.retain(|debugged| debugged != number);
        }
        let built = saved
            .map_err(|reason| reason.within("not every file was saved: ", "."))
            .and_then(|()| self.end_and_build(&waiting, still_running, context).map_err(FileSentences::from));
        match built {
            Ok(build_number) => {
                for start in self.starts.iter_mut().filter(|start| waiting.iter().any(|(number, _)| *number == start.number)) {
                    start.state = StartState::Building;
                    start.build_number = Some(build_number);
                }
                for number in still_running {
                    self.refuse(*number, "its program, which the debugger has let go of, still runs", context);
                }
                Self::tell(context);
            }
            Err(cause) => {
                for (number, _) in waiting {
                    let name = self.starts.iter().find(|start| start.number == number).map_or_default(|start| start.item.name.clone());
                    self.give_up(number, cause.clone().within(&format!("{name} was not started again: "), "."), context);
                }
                self.tell_of_profile(context);
            }
        }
    }

    /// Ends the debugged programs that are started again as `restarted` says, those that have not ended yet, and builds the solution, whose files are saved.
    /// The programs of `still_running` keep their windows. Returns the number of the build.
    ///
    /// # Errors
    ///
    /// Returns why the programs were not ended or nothing is built.
    fn end_and_build(&mut self, restarted: &[(u64, u64)], still_running: &[u64], context: &mut Context<'_, Self>) -> Result<u64, String> {
        let is_debugged = |start: &&StartRecord| self.run.debugged.contains(&start.number);
        let items: Vec<&StartItem> = self.starts.iter().filter(is_debugged).map(|start| &start.item).collect();
        self.check_may_restart(&items, context)?;
        for (_, earlier) in restarted.iter().filter(|(number, _)| !still_running.contains(number)) {
            // The new start opens a window of its own (DEBUGRUN-143).
            self.runners.consoles.update(context, |consoles, consoles_context| consoles.let_go(*earlier, consoles_context));
        }
        if self.starts.iter().any(StartRecord::is_followed_by_debugger) {
            self.debug.update(context, DebugService::stop).map_err(|error| format!("The program could not be ended: {error}."))?;
            self.follow_debugger(context);
        }
        self.build.update(context, BuildService::build_saved_solution)
    }

    /// Checks everything that is known of what is started before a build, and returns the programs that `kind` starts, in their order. `has_place` says whether
    /// the debugged one runs to a place.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be started: there is no startup item, none of its projects builds a program, the debugger is wanted for none of them, or a start
    /// still waits.
    fn plan(&self, kind: StartKind, has_place: bool, app: &App) -> Result<Vec<PlannedStart>, String> {
        self.check_none_waits()?;
        let configuration = self.configuration.read(app);
        let Some(model) = &configuration.model else { return Err("There is no open solution.".to_owned()) };
        if let Some(problem) = configuration.startup_problem(app) {
            return Err(problem);
        }
        let item_of = |candidate: &StartupCandidate, profile: Option<&str>, position: usize| StartItem {
            project: candidate.path.clone(),
            name: candidate.name.clone(),
            solution_path: model.solution_path.clone(),
            profile: profile.map(str::to_owned),
            group: self.last_number.saturating_add(1),
            position,
        };
        let Some(profile) = configuration.chosen_profile(app) else {
            let Some(startup) = configuration.startup_project() else {
                return Err("There is no startup item: no project of the solution can be started.".to_owned());
            };
            self.start_target_of(&startup.path, &startup.name, app)?;
            return Ok(vec![PlannedStart { item: item_of(startup, None, 0), kind, refusal: None }]);
        };
        let name = profile.key.name.as_str();
        let projects = configuration.projects_of(profile);
        let needs_debugger = has_place || kind == StartKind::WithDebugger { should_stop_at_entry: true };
        if needs_debugger && projects.iter().all(|(_, action)| *action != LaunchAction::Start) {
            return Err(format!("The launch profile \"{name}\" starts no project with the debugger, so there is no program that can pause."));
        }
        let mut planned: Vec<PlannedStart> = projects
            .into_iter()
            .enumerate()
            .map(|(position, (candidate, action))| PlannedStart {
                item: item_of(candidate, Some(name), position),
                kind: if action == LaunchAction::Start { kind } else { StartKind::WithoutDebugger },
                refusal: self.start_target_of(&candidate.path, &candidate.name, app).err(),
            })
            .collect();
        // What nothing goes on without: any program at all, and the one that is to pause.
        let is_needed = |start: &&PlannedStart| !needs_debugger || start.kind != StartKind::WithoutDebugger;
        if planned.iter().filter(is_needed).all(|start| start.refusal.is_some()) {
            let refusal = planned.iter().filter(is_needed).find_map(|start| start.refusal.clone()).unwrap_or_default();
            return Err(format!("The launch profile \"{name}\" cannot be started. {refusal}"));
        }
        pause_only_first(&mut planned);
        Ok(planned)
    }

    /// Builds the solution and starts what is started as `kind` says when the build has succeeded. The debugged programs run to `place`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns why nothing is built and nothing starts.
    fn start_item(&mut self, kind: StartKind, place: Option<&RunPlace>, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let planned = self.plan(kind, place.is_some(), context)?;
        self.build_and_start(planned, place, context)
    }

    /// Builds the solution and starts the programs `planned` when the build has succeeded. The debugged ones run to `place`, if there is one. Returns the
    /// number of the first start.
    ///
    /// # Errors
    ///
    /// Returns why nothing is built and nothing starts.
    fn build_and_start(&mut self, planned: Vec<PlannedStart>, place: Option<&RunPlace>, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let build_number = self.build.update(context, BuildService::build_solution)?;
        let first = self.last_number.saturating_add(1);
        self.run = StartRun::default();
        for start in planned {
            let own_place = if start.kind == StartKind::WithoutDebugger { None } else { place.cloned().map(WaitingPlace::new) };
            let number = self.add_start(start.item, start.kind, own_place, Some(build_number), context);
            if let Some(reason) = start.refusal
                && let Some(added) = self.starts.iter_mut().find(|added| added.number == number)
            {
                added.state = StartState::NotStarted { reason: reason.into() };
                self.run.debugged.retain(|debugged| *debugged != number);
            }
        }
        Ok(first)
    }

    /// Adds the start of `item` for whoever runs the command, which waits for the build `build_number`, or for the files to be saved when there is none yet,
    /// and returns its number.
    fn add_start(&mut self, item: StartItem, kind: StartKind, place: Option<WaitingPlace>, build_number: Option<u64>, context: &mut Context<'_, Self>) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        let origin = CommandDispatcher::origin(context);
        let state = if build_number.is_some() { StartState::Building } else { StartState::Saving };
        if item.profile.is_some() {
            self.run.of_profile.push(self.last_number);
        }
        if kind != StartKind::WithoutDebugger {
            self.run.debugged.push(self.last_number);
        }
        self.starts.push_front(StartRecord { number: self.last_number, kind, item, place, build_number, origin, launch_settings: None, state });
        self.forget_old_starts();
        Self::tell(context);
        self.last_number
    }

    /// Forgets all but the last starts, except for those that something still goes on with.
    fn forget_old_starts(&mut self) {
        let of_profile = &self.run.of_profile;
        let mut place = 0_usize;
        self.starts.retain(|start| {
            place = place.saturating_add(1);
            place <= RECENT_START_COUNT || start.state.is_waiting() || start.is_followed_by_debugger() || of_profile.contains(&start.number)
        });
    }

    /// Moves the place that the program of a waiting start runs to with the text of its file, to which `event` happened (DEBUGRUN-120).
    fn follow_edits(&mut self, event: &DocumentEditsEvent<'_>) {
        for start in self.starts.iter_mut().filter(|start| matches!(start.state, StartState::Building | StartState::Queued | StartState::Reading)) {
            if let Some(place) = &mut start.place {
                place.follow(event);
            }
        }
    }

    /// Tells the observers and the toolbar that a start changed.
    fn tell(context: &mut Context<'_, Self>) {
        refresh_main_window_overlays(context);
        context.notify();
    }

    /// Goes on with the starts that wait for their build, once that build has ended: starts their programs when it succeeded (STARTBAR-022, REFS-064), for the
    /// one on whose behalf the build went on (BUILD-074).
    fn follow_build(&mut self, context: &mut Context<'_, Self>) {
        let Some(build_number) = self.starts.iter().find(|start| start.state == StartState::Building).map(|start| start.build_number) else { return };
        let origin = build_number.and_then(|number| SolutionBuilds::origin_of(context, number));
        let cause: Option<FileSentences> = match build_number.and_then(|number| self.build.read(context).state_of(number)) {
            Some((BuildState::Waiting | BuildState::Running | BuildState::Cancelling, _)) => return,
            Some((BuildState::Succeeded, _)) => None,
            Some((BuildState::Failed, _)) => Some("the build failed".to_owned().into()),
            Some((BuildState::Cancelled, _)) => Some("the build was cancelled".to_owned().into()),
            // The status bar names the file that could not be saved here too (BUILD-021).
            Some((BuildState::NotStarted, Some(reason))) => Some(reason.within("the build did not start: ", ".")),
            Some((BuildState::NotStarted, None)) | None => Some("the build did not start".to_owned().into()),
        };
        let mut numbers = Vec::new();
        for start in self.starts.iter_mut().rev().filter(|start| start.state == StartState::Building && start.build_number == build_number) {
            start.origin = origin.unwrap_or(start.origin);
            start.state = StartState::Queued;
            numbers.push(start.number);
        }
        self.run.stop_count = Some(self.debug.read(context).stop_count());
        if let Some(cause) = cause {
            for number in numbers {
                self.refuse_because(number, cause.clone(), context);
            }
        }
        self.start_next(context);
    }

    /// Starts the program of the next start in the queue, once the one before it was started or could not be, and says how a launch profile went when it was
    /// the last one (REFS-064).
    fn start_next(&mut self, context: &mut Context<'_, Self>) {
        // Each start that is tried leaves the queue, whatever comes of it.
        loop {
            self.give_up_run(context);
            if self.starts.iter().any(|start| matches!(start.state, StartState::Reading | StartState::Starting)) {
                break;
            }
            let Some(number) = self.starts.iter().rev().find(|start| start.state == StartState::Queued).map(|start| start.number) else { break };
            self.start_program(number, context);
        }
        self.tell_of_profile(context);
    }

    /// Returns the numbers of the starts that wait for their turn or for their launch settings, in their order.
    fn not_begun(&self) -> Vec<u64> {
        self.starts.iter().rev().filter(|start| matches!(start.state, StartState::Queued | StartState::Reading)).map(|start| start.number).collect()
    }

    /// Gives up the starts that still wait when debugging was stopped, or when one of several programs with the debugger could not be started. In that case the
    /// ones that are debugged already are ended too (DEBUGRUN-159).
    fn give_up_run(&mut self, context: &mut Context<'_, Self>) {
        let Some(stop_count) = self.run.stop_count else { return };
        let is_stopped = self.debug.read(context).stop_count() != stop_count;
        let is_refused = |start: &&StartRecord| self.run.debugged.contains(&start.number) && start.state.refusal().is_some();
        let failed = self.starts.iter().rev().find(is_refused).filter(|_| self.run.debugged.len() > 1);
        let (cause, failed_number) = match failed {
            _ if is_stopped => ("debugging was stopped before its turn came".to_owned(), None),
            Some(start) => (format!("{} could not be started, and they are debugged together or not at all", start.item.name), Some(start.number)),
            None => return,
        };
        self.run.debugged.clear();
        self.run.stop_count = None;
        self.run.failed = failed_number;
        for number in self.not_begun() {
            self.refuse(number, &cause, context);
        }
        if failed_number.is_some() && self.starts.iter().any(StartRecord::is_followed_by_debugger) {
            self.run.has_ended_others = true;
            if let Err(error) = self.debug.update(context, DebugService::stop) {
                tracing::debug!(%error, "the other programs had ended already");
            }
            self.take_all_progress(context);
        }
    }

    /// Says in the status bar how many programs of a launch profile were started, and why the first of the others was not, once none of them waits (REFS-064).
    /// When one has kept the others from being debugged, it is that one's reason (DEBUGRUN-159).
    fn tell_of_profile(&mut self, context: &mut Context<'_, Self>) {
        let run: Vec<&StartRecord> = self.starts.iter().rev().filter(|start| self.run.of_profile.contains(&start.number)).collect();
        let Some(name) = run.first().and_then(|start| start.item.profile.as_deref()) else { return };
        if run.iter().any(|start| start.state.is_waiting()) {
            return;
        }
        let reasons: Vec<&FileSentences> = run.iter().filter_map(|start| start.state.refusal()).collect();
        let started_count = run.len().saturating_sub(reasons.len());
        let summary = if self.run.has_ended_others {
            format!("The programs of the launch profile \"{name}\" are not debugged any more, because not all of them could be started.")
        } else {
            format!("{started_count} of {} programs of the launch profile \"{name}\" were started.", run.len())
        };
        let failed = run.iter().find(|start| Some(start.number) == self.run.failed).and_then(|start| start.state.refusal());
        let told = failed.or_else(|| reasons.first().copied());
        let sentences = told.map_or_else(|| summary.clone().into(), |reason| reason.clone().within(&format!("{summary} "), "."));
        self.run.of_profile.clear();
        self.forget_old_starts();
        StatusMessage::set_about_files(context, sentences);
    }

    /// Drops the start that waits for the files or the build of a solution that is not open any more (STARTBAR-022).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let open_path = self.solution.read(context).session().map(|session| session.solution().path().to_path_buf());
        let dropped: Vec<u64> = self
            .starts
            .iter()
            .filter(|start| {
                matches!(start.state, StartState::Saving | StartState::Building | StartState::Queued | StartState::Reading)
                    && open_path.as_deref() != Some(start.item.solution_path.as_path())
            })
            .map(|start| start.number)
            .collect();
        for number in dropped {
            self.refuse(number, "its solution was closed before the build had ended", context);
        }
        self.tell_of_profile(context);
    }

    /// Gives up the start `number`, whose program is not started because of `cause`, and says so in the status bar (STARTBAR-022).
    fn refuse(&mut self, number: u64, cause: &str, context: &mut Context<'_, Self>) {
        self.refuse_because(number, cause.to_owned().into(), context);
    }

    /// Does what [`Self::refuse`] does for a `cause` that can name files.
    fn refuse_because(&mut self, number: u64, cause: FileSentences, context: &mut Context<'_, Self>) {
        let Some(start) = self.starts.iter().find(|start| start.number == number) else { return };
        let reason = cause.within(&format!("{} was not started, because ", start.item.name), ".");
        self.give_up(number, reason, context);
    }

    /// Gives up the start `number` for `reason`, which the status bar says.
    fn give_up(&mut self, number: u64, reason: impl Into<FileSentences>, context: &mut Context<'_, Self>) {
        let reason = reason.into();
        let Some(start) = self.starts.iter_mut().find(|start| start.number == number) else { return };
        StatusMessage::set_about_files(context, reason.clone());
        start.state = StartState::NotStarted { reason };
        Self::tell(context);
    }

    /// Reads the launch settings of the project of the start `number` in the background, and then starts its program with them (DEBUGRUN-180).
    fn start_program(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(start) = self.starts.iter_mut().find(|start| start.number == number) else { return };
        start.state = StartState::Reading;
        let (project, solution_path) = (start.item.project.clone(), start.item.solution_path.clone());
        let reading = context.background_spawn(async move { LaunchSettings::read(&project, &solution_path, &|name| env::var(name).ok()) });
        context
            .spawn(async move |service, task_context| {
                let settings = reading.await;
                if service.update(task_context, |this, update_context| this.take_launch_settings(number, settings, update_context)).is_err() {
                    tracing::debug!("launch settings were read after the starts were gone");
                }
            })
            .detach();
        Self::tell(context);
    }

    /// Goes on with the start `number` once the launch settings of its project were read, unless it was dropped meanwhile, and then with the next one.
    fn take_launch_settings(&mut self, number: u64, settings: Result<Option<LaunchSettings>, LaunchSettingsError>, context: &mut Context<'_, Self>) {
        // Debugging may have been stopped while they were read, and then the program does not begin a session of its own (DEBUGRUN-159).
        self.give_up_run(context);
        if let Some(start) = self.starts.iter_mut().find(|start| start.number == number && start.state == StartState::Reading) {
            match settings {
                Ok(settings) => {
                    start.launch_settings = settings;
                    self.start_with_settings(number, context);
                }
                Err(error) => self.refuse(number, &error.to_string(), context),
            }
        }
        self.start_next(context);
    }

    /// Starts the program of the start `number` as its kind says, with the start target that is known now (STARTBAR-022) and its launch settings.
    fn start_with_settings(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(start) = self.starts.iter().find(|start| start.number == number) else { return };
        let (kind, project, name, origin) = (start.kind, start.item.project.clone(), start.item.name.clone(), start.origin);
        let place = start.place.as_ref().map(WaitingPlace::now);
        let settings = start.launch_settings.clone();
        // The build took a while, so whoever is behind it is looked at once more (MCPOPTIONS-066).
        if let Err(refusal) = Evaluations::clear_for(context, origin, EvaluationWork::Run) {
            return self.give_up(number, refusal, context);
        }
        let target = match self.start_target_of(&project, &name, context) {
            Ok(target) => with_launch_settings(target, settings.as_ref()),
            Err(reason) => return self.give_up(number, reason, context),
        };
        match kind {
            StartKind::WithoutDebugger => {
                let environment = settings.map_or_default(|known| known.environment);
                self.start_process(number, &name, (target, environment), context);
            }
            StartKind::WithDebugger { should_stop_at_entry } => {
                let of_options = environment_of_start(context);
                let launch = LaunchRequest {
                    program: target.command,
                    arguments: target.arguments,
                    working_directory: target.working_directory,
                    environment: match &settings {
                        Some(settings) => settings.environment_over(of_options),
                        None => of_options,
                    },
                    should_stop_at_entry,
                    is_limited_to_user_code: SettingsRegistry::get(context, &MY_CODE_ONLY),
                    should_step_over_properties: SettingsRegistry::get(context, &STEP_OVER_PROPERTIES),
                };
                let is_beside_others = self.is_beside_others(number);
                let debug_start = DebugStart { number, project, name, launch, connect: self.debugger_starter() };
                let (prepared, environment) = self
                    .runners
                    .consoles
                    .update(context, |consoles, consoles_context| consoles.prepare(debug_start, target.is_console_program, is_beside_others, consoles_context));
                self.start_debugging((with_program_check(prepared), environment), place, origin, context);
            }
        }
    }

    /// Returns whether another program of the launch profile was debugged before the start `number`, which then joins its session (DEBUGRUN-152).
    fn is_beside_others(&self, number: u64) -> bool {
        self.run.debugged.iter().any(|other| *other < number)
    }

    /// Returns what starts the debugger of one start.
    fn debugger_starter(&self) -> DebuggerStarter {
        let connect = Arc::clone(&self.runners.debugger);
        Box::new(move || connect())
    }

    /// Begins the debugging session of `start` for `origin`, which starts the debugger and hands it the program (DEBUGRUN-020), which runs to `place`, if there
    /// is one, and gets the variables too that are in the environment once the debugger was started. The second program of a launch profile joins the session
    /// of the first (DEBUGRUN-152). What comes of it, the service of the session tells ([`Self::follow_debugger`]).
    fn start_debugging(
        &mut self,
        (start, environment): (DebugStart, LateEnvironment),
        place: Option<RunPlace>,
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) {
        let number = start.number;
        let is_beside_others = self.is_beside_others(number);
        let debug = self.debug.clone();
        let begun = CommandDispatcher::run_for(context, origin, |app| {
            debug.update(app, |service, service_context| {
                match place {
                    joined if is_beside_others => {
                        service.begin_beside(start, joined.as_ref(), service_context);
                        Ok(())
                    }
                    Some(place) => service.begin_to(start, &place, service_context),
                    None => service.begin(start, service_context),
                }?;
                service.set_late_environment(environment);
                Ok::<(), DebugServiceError>(())
            })
        });
        match begun {
            Ok(()) => {
                if let Some(waiting) = self.starts.iter_mut().find(|waiting| waiting.number == number) {
                    waiting.state = StartState::Starting;
                }
                Self::tell(context);
            }
            Err(error) => {
                self.runners.consoles.update(context, |consoles, consoles_context| consoles.let_go(number, consoles_context));
                self.refuse(number, &error.to_string(), context);
            }
        }
    }

    /// Takes what the service of the debugging session tells about the starts that run under the debugger (DEBUGRUN-077), and goes on with the next one of a
    /// launch profile.
    fn follow_debugger(&mut self, context: &mut Context<'_, Self>) {
        if self.take_all_progress(context) {
            self.start_next(context);
        }
    }

    /// Takes how far the debuggers are with all starts that they follow, and returns whether there is one.
    fn take_all_progress(&mut self, context: &mut Context<'_, Self>) -> bool {
        let followed: Vec<u64> = self.starts.iter().rev().filter(|start| start.is_followed_by_debugger()).map(|start| start.number).collect();
        for number in &followed {
            self.take_progress(*number, context);
        }
        !followed.is_empty()
    }

    /// Takes how far the debugger is with the start `number`.
    fn take_progress(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let state = match self.debug.read(context).progress_of(number) {
            Some(DebugProgress::Starting) => StartState::Starting,
            Some(DebugProgress::Running { process_id }) => StartState::Running { process_id },
            Some(DebugProgress::Ended { process_id, exit_code }) => StartState::Ended { process_id, exit_code },
            Some(DebugProgress::Detached { process_id }) => StartState::Detached { process_id },
            Some(DebugProgress::NotStarted { cause }) => return self.refuse(number, &cause, context),
            None => return,
        };
        if let Some(followed) = self.starts.iter_mut().find(|followed| followed.number == number && followed.state != state) {
            followed.state = state;
            Self::tell(context);
        }
    }

    /// Starts the program of the start `number`, of the project called `name`, as a process of its own on a thread of its own (STARTBAR-022,
    /// STARTBAR-023), with the variables of `environment` besides those of Rustide.
    fn start_process(&mut self, number: u64, name: &str, (target, environment): (StartTarget, BTreeMap<String, String>), context: &mut Context<'_, Self>) {
        let program = ProgramStart {
            command: target.command,
            arguments: target.arguments,
            working_directory: PathBuf::from(target.working_directory),
            environment,
            is_console_program: target.is_console_program,
        };
        let (events, received) = async_channel::unbounded();
        let starter = Arc::clone(&self.runners.starter);
        let thread = thread::Builder::new().name(format!("start-{number}")).spawn(move || run_program(&starter, &program, &events));
        if let Err(error) = thread {
            return self.give_up(number, format!("{name} could not be started: {error}"), context);
        }
        if let Some(start) = self.starts.iter_mut().find(|start| start.number == number) {
            start.state = StartState::Starting;
        }
        context
            .spawn(async move |service, task_context| {
                while let Ok(event) = received.recv().await {
                    if service.update(task_context, |this, update_context| this.take_program_event(number, event, update_context)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        Self::tell(context);
    }

    /// Takes what the thread of the start `number` tells about its program, and goes on with the next one of a launch profile (STARTBAR-043, REFS-064).
    fn take_program_event(&mut self, number: u64, event: ProgramEvent, context: &mut Context<'_, Self>) {
        self.note_program_event(number, event, context);
        self.start_next(context);
    }

    /// Notes what the thread of the start `number` tells about its program (STARTBAR-043).
    fn note_program_event(&mut self, number: u64, event: ProgramEvent, context: &mut Context<'_, Self>) {
        let Some(start) = self.starts.iter_mut().find(|start| start.number == number) else { return };
        match event {
            ProgramEvent::Missing(cause) => return self.refuse(number, &cause, context),
            ProgramEvent::Started(Ok(process_id)) => {
                start.state = StartState::Running { process_id: Some(process_id) };
                StatusMessage::set(context, format!("{} was started.", start.item.name));
            }
            ProgramEvent::Started(Err(reason)) => {
                let reason = format!("{} could not be started: {reason}", start.item.name);
                return self.give_up(number, reason, context);
            }
            ProgramEvent::Ended(exit_code) => {
                if let StartState::Running { process_id } = start.state {
                    start.state = StartState::Ended { process_id, exit_code: exit_code.map(i64::from) };
                }
            }
        }
        Self::tell(context);
    }

    /// Returns the state `debug.starts` for whoever reads it now (STARTBAR-043). What launch settings gave a program is kept from an agent that may not read
    /// the values of variables either (DEBUGRUN-185).
    fn state(&self, app: &App) -> Value {
        let (access, may_read_values) = (FileAccess::now(app), AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT));
        json!({
            "isStarting": self.is_starting(),
            "starts": self.starts.iter().map(|start| start.to_json(&access, &may_read_values)).collect::<Vec<Value>>(),
        })
    }
}

/// How far a start has come (STARTBAR-043).
#[derive(Debug, Clone, PartialEq, Eq)]
enum StartState {
    /// The files are being saved, before the program that is debugged is ended to start it again (DEBUGRUN-124).
    Saving,
    /// The solution is being built for it.
    Building,
    /// The build has succeeded, and the program is started when those before it in the launch profile were (REFS-064).
    Queued,
    /// The build has succeeded, and the launch settings of the project are being read (DEBUGRUN-180).
    Reading,
    /// The build has succeeded, and the program is being started.
    Starting,
    /// The program was started and has not ended, as far as it is known.
    Running {
        /// The process that was started; `None` until the debugger has told it.
        process_id: Option<u32>,
    },
    /// The program has ended.
    Ended {
        /// The process that was started, when it is known.
        process_id: Option<u32>,
        /// Its exit code, when the system or the debugger told one.
        exit_code: Option<i64>,
    },
    /// The debugger has let go of the program, which nothing follows any more (DEBUGRUN-161).
    Detached {
        /// The process, when it is known.
        process_id: Option<u32>,
    },
    /// The program was not started.
    NotStarted {
        /// Why, as a sentence.
        reason: FileSentences,
    },
}

impl StartState {
    /// Returns what automation calls the state.
    const fn name(&self) -> &'static str {
        match self {
            Self::Saving => "saving",
            Self::Building => "building",
            Self::Queued | Self::Reading | Self::Starting => "starting",
            Self::Running { .. } => "running",
            Self::Ended { .. } => "ended",
            Self::Detached { .. } => "detached",
            Self::NotStarted { .. } => "notStarted",
        }
    }

    /// Returns whether the start still waits for the files, for its build or for its program to start.
    const fn is_waiting(&self) -> bool {
        matches!(self, Self::Saving | Self::Building | Self::Queued | Self::Reading | Self::Starting)
    }

    /// Returns why the program was not started, if it was not.
    const fn refusal(&self) -> Option<&FileSentences> {
        match self {
            Self::Saving
            | Self::Building
            | Self::Queued
            | Self::Reading
            | Self::Starting
            | Self::Running { .. }
            | Self::Ended { .. }
            | Self::Detached { .. } => None,
            Self::NotStarted { reason } => Some(reason),
        }
    }
}

/// The project that a start is about.
#[derive(Debug, Clone)]
struct StartItem {
    /// The project file of the project that is started.
    project: PathBuf,
    /// The project's name.
    name: String,
    /// The solution that the project belongs to.
    solution_path: PathBuf,
    /// The launch profile that it is started with, if it is.
    profile: Option<String>,
    /// The number of the first start of those that were started together at first, by which Restart finds them again (DEBUGRUN-160).
    group: u64,
    /// Its place among them.
    position: usize,
}

/// A program that Restart starts again.
#[derive(Debug)]
struct StartAgain {
    /// The number of the start that it repeats.
    earlier: u64,
    /// The process that the debugger has let go of, which may still run.
    detached_process: Option<u32>,
    /// How it is run.
    kind: StartKind,
    /// Its project.
    item: StartItem,
}

/// A program that is to be started once the solution is built.
#[derive(Debug)]
struct PlannedStart {
    /// Its project.
    item: StartItem,
    /// How it is run.
    kind: StartKind,
    /// Why it cannot be started, when that is known already. The others of its launch profile are started all the same.
    refusal: Option<String>,
}

/// One start of the startup project.
#[derive(Debug)]
struct StartRecord {
    /// Its number, which grows with each start.
    number: u64,
    /// How it runs its program.
    kind: StartKind,
    /// The project that is started.
    item: StartItem,
    /// The place that its program runs to, when there is one.
    place: Option<WaitingPlace>,
    /// The number of the build that the start waits for or has waited for; `None` until there is one.
    build_number: Option<u64>,
    /// For whom it goes on: for whoever started it, or for the agent that answered a question about its build (BUILD-074). The session that follows the build
    /// is begun for the same one (DEBUGRUN-081).
    origin: CommandOrigin,
    /// What the launch settings of its project say, once they were read and when there are any (DEBUGRUN-180).
    launch_settings: Option<LaunchSettings>,
    /// How far it has come.
    state: StartState,
}

impl StartRecord {
    /// Returns whether the service of the debugging session tells what becomes of the start: it runs under the debugger, and the debugger was or is
    /// being started for it and has not ended.
    fn is_followed_by_debugger(&self) -> bool {
        let is_with_debugger = match self.kind {
            StartKind::WithoutDebugger => false,
            StartKind::WithDebugger { .. } => true,
        };
        is_with_debugger && matches!(self.state, StartState::Starting | StartState::Running { .. })
    }

    /// Returns what repeats the start, without a pause at its beginning; `None` while its program is not to be started once more, because it runs without the
    /// debugger or was not started (DEBUGRUN-160).
    fn again(&self) -> Option<StartAgain> {
        let is_over = matches!(self.state, StartState::Ended { .. } | StartState::Detached { .. });
        if !is_over && !self.is_followed_by_debugger() {
            return None;
        }
        let kind = match self.kind {
            StartKind::WithoutDebugger => StartKind::WithoutDebugger,
            StartKind::WithDebugger { .. } => StartKind::WithDebugger { should_stop_at_entry: false },
        };
        let detached_process = if let StartState::Detached { process_id } = self.state { process_id } else { None };
        Some(StartAgain { earlier: self.number, detached_process, kind, item: self.item.clone() })
    }

    /// Returns the start as the state `debug.starts` lists it for somebody with `access`. `may_read_values` holds what stands in place of what launch settings
    /// gave the program, for whoever may not read that.
    fn to_json(&self, access: &FileAccess, may_read_values: &Result<(), String>) -> Value {
        let (reason, process_id, exit_code) = match &self.state {
            StartState::Saving | StartState::Building | StartState::Queued | StartState::Reading | StartState::Starting => (None, None, None),
            StartState::Running { process_id } | StartState::Detached { process_id } => (None, *process_id, None),
            StartState::Ended { process_id, exit_code } => (None, *process_id, *exit_code),
            StartState::NotStarted { reason } => (reason.message_for(access), None, None),
        };
        let mut start = json!({
            "number": self.number,
            "project": self.item.project.to_string_lossy(),
            "name": self.item.name,
            "withDebugger": self.kind != StartKind::WithoutDebugger,
            "buildNumber": self.build_number,
            "state": self.state.name(),
        });
        if let Some(fields) = start.as_object_mut() {
            fields.extend(self.item.profile.as_ref().map(|profile| ("profile".to_owned(), json!(profile))));
            fields.extend(self.launch_settings.as_ref().map(|settings| ("launchSettings".to_owned(), settings_to_json(settings, may_read_values))));
            fields.extend(reason.map(|reason| ("reason".to_owned(), json!(reason))));
            fields.extend(process_id.map(|process_id| ("processId".to_owned(), json!(process_id))));
            fields.extend(exit_code.map(|exit_code| ("exitCode".to_owned(), json!(exit_code))));
        }
        start
    }
}

/// Lets only the first of the debugged programs of `planned` pause at its first statement (REFS-064).
fn pause_only_first(planned: &mut [PlannedStart]) {
    let debugged = planned.iter_mut().filter(|start| start.refusal.is_none() && start.kind != StartKind::WithoutDebugger);
    for later in debugged.skip(1) {
        later.kind = StartKind::WithDebugger { should_stop_at_entry: false };
    }
}

/// Returns `target` with what `settings` say about the arguments and the folder of its program (DEBUGRUN-181, DEBUGRUN-183).
fn with_launch_settings(target: StartTarget, settings: Option<&LaunchSettings>) -> StartTarget {
    let mut target = target;
    if let Some(settings) = settings {
        target.arguments.extend(settings.arguments.iter().cloned());
        if let Some(directory) = &settings.working_directory {
            target.working_directory = directory.to_string_lossy().into_owned();
        }
    }
    target
}

/// Returns `settings` as the state `debug.starts` has them, without the values when `may_read_values` holds what stands in their place (DEBUGRUN-185).
fn settings_to_json(settings: &LaunchSettings, may_read_values: &Result<(), String>) -> Value {
    let (profile, names) = (&settings.profile, settings.environment.keys().collect::<Vec<&String>>());
    match may_read_values {
        Ok(()) => json!({
            "profile": profile,
            "variableNames": names,
            "arguments": settings.arguments,
            "workingDirectory": settings.working_directory.as_ref().map(|directory| directory.to_string_lossy()),
            "environment": settings.environment,
        }),
        Err(withheld) => json!({ "profile": profile, "variableNames": names, "withheld": withheld }),
    }
}

/// What the thread of a start tells about its program.
#[derive(Debug)]
enum ProgramEvent {
    /// The file of the program is not there, as these words say, so nothing was started (DEBUGRUN-150).
    Missing(String),
    /// The program was started as the process with this identifier, or could not be.
    Started(Result<u32, String>),
    /// The program has ended, with this exit code when the system told one.
    Ended(Option<i32>),
}

/// Starts `program` with `starter` if its file is there, tells `events` how that went, waits until the program has ended, and tells that too. It runs on the
/// thread of a start.
fn run_program(starter: &ProgramStarter, program: &ProgramStart, events: &Sender<ProgramEvent>) {
    let (outcome, wait) = match check_command_exists(&program.command, &program.arguments) {
        Ok(()) => match starter(program) {
            Ok(running) => (ProgramEvent::Started(Ok(running.process_id)), Some(running.wait)),
            Err(reason) => (ProgramEvent::Started(Err(reason)), None),
        },
        Err(error) => (ProgramEvent::Missing(error.to_string()), None),
    };
    if events.send_blocking(outcome).is_err() {
        return;
    }
    if let Some(wait) = wait
        && events.send_blocking(ProgramEvent::Ended(wait())).is_err()
    {
        tracing::debug!("a started program ended after Rustide had stopped following its start");
    }
}

/// Returns `start` so that it looks for its program before anything else happens, on the thread that starts the debugger: when the program is not there,
/// neither a console window nor the debugger comes (DEBUGRUN-150).
fn with_program_check(start: DebugStart) -> DebugStart {
    let DebugStart { number, project, name, launch, connect } = start;
    let checked = launch.clone();
    DebugStart { number, project, name, launch, connect: Box::new(move || check_program_exists(&checked).and_then(|()| connect())) }
}

/// Checks that no program is being debugged, beside which no other is started (STARTBAR-006).
///
/// # Errors
///
/// Returns a sentence that says so.
fn check_no_session(app: &App) -> Result<(), String> {
    if DebugService::phase(app).is_session() {
        return Err("A program is being debugged, so no other can be started until the debugging session has ended.".to_owned());
    }
    Ok(())
}

/// Lets other features start the startup item so that its program runs to a place, through `starts`, and lets such a place follow the edits (DEBUGRUN-120).
///
/// # Errors
///
/// Returns [`RegistrationError::PlaceStarterTaken`] when another feature starts programs to a place already.
fn register_starting_to_a_place(app: &mut App, starts: &Entity<StartService>) -> Result<(), RegistrationError> {
    let followed = starts.clone();
    DocumentEdits::follow(app, Rc::new(move |event, edited_app| followed.update(edited_app, |service, _| service.follow_edits(&event))));
    let (enabling, checked, started) = (starts.clone(), starts.clone(), starts.clone());
    register_place_starter(
        app,
        PlaceStarter {
            can_start: Rc::new(move |asked_app| enabling.read(asked_app).can_start(asked_app)),
            check: Rc::new(move |asked_app| {
                let service = checked.read(asked_app);
                service.plan(StartKind::WithDebugger { should_stop_at_entry: false }, true, asked_app)?;
                service.build.read(asked_app).check_may_build(asked_app)
            }),
            start: Rc::new(move |place, start_app| started.update(start_app, |service, context| service.start_to(&place, context))),
        },
    )
}

/// Adds the starts to `app`: Start Without Debugging, which builds with `build` and starts the startup project of `configuration` with `runners`; the
/// commands of a debugging session, which start it under the debugger; and the state `debug.starts` (STARTBAR-022,
/// STARTBAR-043, DEBUGRUN-075).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command or the state is registered already.
pub(crate) fn register_starts(
    app: &mut App,
    solution: &Entity<SolutionService>,
    build: &Entity<BuildService>,
    configuration: &Entity<ConfigurationService>,
    runners: ProgramRunners,
) -> Result<(), RegistrationError> {
    let service = app.new(|context| StartService::new(solution, build, configuration, runners, context));
    let of_command = service.clone();
    CommandDispatcher::register_starting(
        app,
        start_without_debugging_command(),
        Rc::new(move |arguments, handler_app| {
            of_command.update(handler_app, |starts, context| match arguments.get("project") {
                Some(project) => starts.start_project(Path::new(project), StartKind::WithoutDebugger, context),
                None => starts.start(StartKind::WithoutDebugger, context),
            })
        }),
    )?;
    register_session_commands(app, &service)?;
    register_starting_to_a_place(app, &service)?;
    let of_enablement = service.clone();
    CommandDispatcher::set_enablement(app, START_WITHOUT_DEBUGGING, Rc::new(move |enabled_app| of_enablement.read(enabled_app).can_start(enabled_app)));
    let of_check = service.clone();
    CommandDispatcher::set_run_check(
        app,
        START_WITHOUT_DEBUGGING,
        Rc::new(move |checked_app| check_no_session(checked_app).and_then(|()| of_check.read(checked_app).check_startup(checked_app))),
    );
    StateRegistry::register(
        app,
        "debug.starts",
        "Whether a start still waits for its build or for its program to start; and the last 20 starts, the newest first, each with its number, the project's path and name, the launch profile that it was started with, if any, whether it runs with the debugger, the number of its build, which is null while there is none yet, its state (saving, building, starting, running, ended, detached when the debugger has let go of the program, or notStarted), the reason when it was not started, the process id of what was started, and the exit code when it has ended and the code is known. A start that followed the launch settings of its project has launchSettings: the name of their profile, the names of their variables, and the arguments, the working directory and the environment that they gave the program. For an agent without the permission Read Program Output, withheld stands in place of the last three.",
        Rc::new(move |reader_app| service.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
