//! The [`DebugService`] type.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription, Task};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_debug_adapter::{
    ANSWER_TIME_LIMIT, CallFrame, CallFrameId, DebugAdapterClient, DebugAdapterEvent, DebuggedThreadId, ExceptionBreaks, OutputCategory, PauseReason,
    SourceFile, ThrownException, VariableSetId, has_symbols,
};
use rustide_host_protocol::EvaluationStep;
use rustide_platform::{PathDestination, ProcessMeter, can_be_local_file};
use rustide_workspace::{
    BreakpointBinding, BreakpointId, BreakpointPart, DebugAnswer, DebugSession, DebugSessionEnd, DebugSessionError, DebugSessionEvent, DebugSessionState,
    DebugSessionStep, DebugStepKind, ExpressionAnswer, FinishedPlan, HELD_OUTPUT_PATIENCE, LateEnvironment, LineBreakpoint, OutputEntry, OutputLimits,
    OutputLineKind, OutputText, PausedFrames, RunDestination, STANDSTILL_LOOK_INTERVAL, in_one_line,
};
use serde_json::{Map, Value, json};

use crate::{
    AgentPermissions, BreakpointService, ChosenFrame, CommandDispatcher, DebugPhase, DebugProgress, DebugServiceError, DebugStart, DebuggedExpression,
    DebuggedModule, DebuggedProgram, DebuggedProgramEvent, DebuggedVariables, ExitFinisher, ExitWork, FileAccess, MarkNote, OutputService, PausedCall,
    PausedThread, READ_PROGRAM_OUTPUT, RunPlace, StateRegistry, StatusMessage,
    frame_destinations::FrameDestinations,
    program_group::{ProgramAction, ProgramGroup, ProgramStanding, ProgramView},
    refresh_main_window_overlays, register_exit_work,
    told_program::ToldProgram,
};

/// The name of the output that gets what the debugged program writes and what the debugger reports (DEBUGRUN-025).
const DEBUG_OUTPUT: &str = "Debug";

/// The longest time that an exiting Rustide gives the service. Ending the debugger takes none of it: the processes are ended by force, and a Rustide
/// that exits does not wait until they are gone (DEBUGRUN-029).
const ENDING_PATIENCE: Duration = Duration::from_secs(1);

/// Of how many programs that have ended it is known how. That is more than the longest profile starts in practice, and whoever follows a start asks at once.
const KNOWN_OUTCOME_LIMIT: usize = 100;

/// Tells how much processor time the process with a number has used, or `None` when that is not known. It is asked away from the user interface thread.
pub type ProcessorClock = Arc<dyn Fn(u32) -> Option<Duration> + Send + Sync>;

/// Why the commands that let go of a debugged program are not implemented yet, as whoever runs one is told. A debugger can let go of a program that it was
/// attached to, but Rustide only starts programs (DEBUGRUN-161).
pub const DETACHING_OBSTACLE: &str = "The debugger ends a program that it has started when it lets go of it, so the program would not run on.";

/// The application's debug service.
struct MainDebug(Entity<DebugService>);

impl Global for MainDebug {}

/// The debugging session, of which there is one at a time, whether or not a window shows anything of it (specs/debugger/running-and-stepping.md).
///
/// This is the debugging extension point. Its contract:
///
/// - A feature that can start a program begins a session with [`DebugService::begin`]. It gives the program, what starts the debugger, and the number by which
///   it knows its start. The service starts the debugger off the user interface thread, hands it the program and follows it. It ends the debugger, and the
///   program with it, when the session ends, however it ends, and when Rustide ends. Nothing here waits for the debugger (AGENTS.md rule 24).
/// - What starts the debugger may take its time, for what the program needs beside the debugger. Environment variables that are known only then are given with
///   [`DebugService::set_late_environment`] right after [`DebugService::begin`] (DEBUGRUN-144).
/// - There is one session at a time. It begins when the debugger has taken up the conversation and was handed the program. Until then there is none, and when
///   the debugger cannot be started there never was one (DEBUGRUN-076).
/// - A session can have several programs, each with a debugger of its own (DEBUGRUN-152): [`DebugService::begin_beside`] adds one. One of them is the current
///   one, and everything here that speaks of the program means that one, so a feature that shows something of the session has nothing to do for the others.
///   When another program becomes the current one, the number of the pause changes and the observers are told, and what follows the program in time is told the
///   end of the one and the beginning of the other. [`DebugService::programs`] lists all; [`DebugService::choose_program`], [`DebugService::detach_program`]
///   and [`DebugService::terminate_program`] do something with one of them. Commands and breakpoints are for all (DEBUGRUN-154 to DEBUGRUN-157). No command
///   detaches yet, because the debugger ends a program that it has started when it lets go of it ([`DETACHING_OBSTACLE`]).
/// - [`DebugService::resume`], [`DebugService::pause`], [`DebugService::step`] and [`DebugService::stop`] ask the debugger and return at once. Each fails with
///   the state of the session when the session is not in a state for it, and changes nothing then. The state tells what came of a request: it never says that
///   the program runs or is paused before the debugger said so (rule 30). What the debugger refuses is told in the status bar.
/// - [`DebugService::run_to`] lets the paused program run on until it comes to a place, and [`DebugService::begin_to`] begins a session whose program does so
///   from its start (DEBUGRUN-120).
/// - [`DebugService::stop`] also gives up a start whose debugger is still being started, when there is no session yet. [`DebugService::can_stop`] says whether
///   there is anything to stop, and the start is told as one that was not started (DEBUGRUN-085).
/// - Whoever shows something of the session observes the service's entity, which notifies on every change, and reads it: [`DebugService::phase`] for what
///   enables commands, [`DebugService::progress_of`] for the start that began a session. How the last start ended stays known until the next session is begun.
/// - The service remembers for whom the session was begun and for whom the program was let run last. A feature that opens a file because the program has paused
///   there does so for the one that [`DebugService::pauses_for`] names, and keeps the file from an agent that may not use it (DEBUGRUN-081). So whoever begins
///   a session later than the command that asked for it does it on behalf of whoever ran that command ([`CommandDispatcher::run_for`]).
/// - The breakpoints are the [`BreakpointService`]'s. The session takes them from it when it begins, before the program runs, and is told each change after
///   that; whoever begins a session does nothing for them (BREAKPOINT-004).
/// - The state `debug.session` tells the session to agents (DEBUGRUN-076). The output "Debug" gets what the program writes and what the debugger reports, and
///   is chosen when a session is begun (DEBUGRUN-006, DEBUGRUN-025). The service registers it when the first session is begun, so a Rustide in which nothing is
///   debugged has no output of this name. An agent reads that output only with the permission Read Program Output (DEBUGRUN-082).
/// - Whoever follows what happens to the program in time, such as its pauses, its steps and what it writes, subscribes to the service, which emits a
///   [`DebuggedProgramEvent`] for each at the moment at which the debugger tells of it. A pause that is none for the user, because a condition did not hold or
///   the breakpoint only writes a message, is never told, and neither is a debugger that did not start.
/// - Whoever needs the modules that the program loads subscribes to the service, which emits a [`DebuggedModule`] for each. [`DebugService::warn`] tells the
///   user something about the session that did not go as wished, without stopping it.
/// - One call of the paused thread is the current one, whose variables and statement features show: the newest, until a feature lets the user choose another
///   one with [`DebugService::choose_frame`]. The observers are told, and read it with [`DebugService::current_frame`] (VARIABLES-060). Each choice is also
///   emitted as a [`ChosenFrame`], for what brings the source of the call into view. The service does not know which files an agent may use: a command that
///   chooses a call for somebody checks that first (DEBUGRUN-117).
/// - The current thread is the one that paused, until a feature lets the user choose another one of [`DebugService::threads`] with
///   [`DebugService::choose_thread`]. Its calls take the place of the others under a new number of [`DebugService::paused_frames`], so that whoever shows
///   something of a call follows a chosen thread as it follows a pause. Whoever shows the threads has them listed with [`DebugService::list_threads`]
///   (DEBUGRUN-168).
/// - An agent is told nothing of a frame whose source lies outside the folders that it may use (DEBUGRUN-117). [`DebugService::check_frame_file`] is the one
///   place that decides it: at each pause the service finds out anew in the background where the paths of the frames lead, and until then every one counts as
///   outside. Whatever tells an agent something of a frame asks it each time. A message in the status bar that is about a frame is shown with
///   [`StatusMessage::set_about_frame`], and the reason of a command that failed is returned with [`CommandDispatcher::reason_about_frame`]; both ask it.
/// - [`DebugService::list_scopes`] and [`DebugService::list_variables`] ask the debugger for the variables of the paused program and return at once. The
///   answers are emitted as [`DebuggedVariables`], to every subscriber. An answer that comes when the program has run on is dropped (AGENTS.md rule 25).
/// - What was asked that way is cancelled at the debugger before Continue and a step, so that these do not wait behind it. When the debugger refuses them, the
///   subscribers get [`DebuggedVariables::Cancelled`] and ask again for what they still need. A feature that needs nothing of what was asked any more, because
///   another call is the current one, says so with [`DebugService::cancel_variables`]; that ends the requests of every feature, so each asks anew for the call
///   that is current then (DEBUGRUN-027).
/// - [`DebugService::evaluate`] has an expression of the user evaluated in the current call, one at a time. It runs code of the program, so whoever offers it
///   to an agent asks for the permission to run programs as well as for that to read what a program holds. What comes of it is emitted once as a
///   [`DebuggedExpression`], however it ends. As it can change any value, the subscribers of the variables get [`DebuggedVariables::Outdated`] after it and ask
///   for theirs again (IMMEDIATE-013). A Continue and a step do not wait behind it: they end it. Whoever has several expressions that belong together keeps the
///   [`DebugService::current_call`] of the first one and has all of them evaluated there with [`DebugService::evaluate_in`], which refuses once the program has
///   run on (IMMEDIATE-038).
/// - Whoever shows the value of what a user typed asks the [`crate::ExpressionService`], which has the language read it first. Only that service has plans
///   carried out here (EXPREAD-003).
/// - A feature by which the user chooses the exceptions to pause at tells them with [`DebugService::set_exception_breaks`], when it is registered and on every
///   change. The service keeps them, for a session that goes on and for every later one. Without such a feature a program pauses only at exceptions that
///   nothing handles (DEBUGRUN-063, DEBUGRUN-065).
/// - [`DebugService::thrown_exception`] tells the exception that the program is paused at, or why the debugger did not tell it, and the observers hear of it. A
///   feature that has something to tell at the statement of the pause gives it with [`DebugService::set_pause_note`]. Whoever marks that statement puts the
///   note there. It belongs to the pause and is gone with it (DEBUGRUN-060).
/// - The debugger can say that the program runs while it holds the program for good. After a Break All the service finds that out in the background, and tells
///   it in the status bar, in the output "Debug" and in the state. The session goes on until somebody ends it (DEBUGRUN-130).
///
/// The service registers no command. The commands of a session belong to the feature that starts programs, which runs them through this service
/// (DEBUGRUN-075).
pub struct DebugService {
    /// The output "Debug", from the first session on.
    output: Option<OutputText>,
    /// Where a debugged program, named by the number of its start, or its debugger wrote last. Only what the same one writes next goes on in a line that has
    /// not ended (DEBUGRUN-006, DEBUGRUN-162).
    last_written_in: Option<(u64, OutputCategory)>,
    /// The programs of the session with their debuggers, also those that are being started, in the order of their start.
    runs: Vec<DebugRun>,
    /// Which of the programs is the current one, and how they stop and go on together.
    group: ProgramGroup,
    /// How often each breakpoint was hit in the programs of the session that have ended.
    ended_hits: HashMap<BreakpointId, u64>,
    /// How often everything was stopped.
    stop_count: u64,
    /// The exceptions that programs pause at, once a feature has told them (DEBUGRUN-065).
    exception_breaks: Option<ExceptionBreaks>,
    /// What the state tells of how the last session ended.
    last_end: Option<Value>,
    /// The starts of this session, or of the last one, whose programs or debuggers have ended, each with how far it had come, the latest last.
    outcomes: VecDeque<(u64, DebugProgress)>,
    /// How often another thread was made the current one in this session. With each of them the calls and everything about them count as those of another
    /// pause (DEBUGRUN-168).
    thread_choices: u64,
    /// How many expressions were evaluated, which numbers them.
    expression_count: u64,
    /// Tells how much processor time the debugged program has used (DEBUGRUN-130).
    processor_clock: ProcessorClock,
    /// Ends the debugger when Rustide ends.
    _quit: Subscription,
}

/// A debugger with the program it was started for.
#[derive(Debug)]
struct DebugRun {
    /// Brings what the debugger reports to the session. It comes before the session, so that it is dropped first.
    _following: Task<()>,
    /// For each category that has written text without a line end lately, what shows it when nothing follows (DEBUGRUN-006).
    held_output: Vec<(OutputCategory, Task<()>)>,
    /// What looks next whether the program stands still, once somebody has to (DEBUGRUN-130).
    standstill_look: Option<Task<()>>,
    /// The number of the start.
    number: u64,
    /// The project file of the project that was started.
    project: PathBuf,
    /// The project's name.
    name: String,
    /// The file that was started.
    path: String,
    /// Whether this program alone was to be ended.
    is_terminated: bool,
    /// Whether the user has asked to detach the program, and the debugger has not refused it.
    is_detaching: bool,
    /// The name of the file with the program's own code, when it is known.
    module_name: Option<String>,
    /// The session.
    session: DebugSession,
    /// What the subscribers were told of the program.
    told: ToldProgram,
    /// Whether the debugger has said that the program runs or is paused.
    has_run: bool,
    /// For whom the session was begun.
    begun_for: CommandOrigin,
    /// For whom the program was let run last: by the start, or by a step or Continue since that the debugger did not refuse.
    let_run_for: CommandOrigin,
    /// For whom the program was let run before the step or Continue that the debugger has neither done nor refused yet, with the number of the pause that the
    /// program was in then.
    let_run_before: Option<(CommandOrigin, u64)>,
    /// The number of the pause in which a thread was chosen last (DEBUGRUN-168).
    thread_chosen_in: Option<u64>,
    /// The place of the call that was chosen among those of the paused thread, with the number of the pause that it was chosen in (VARIABLES-060).
    chosen_frame: Option<(u64, usize)>,
    /// Where the paths of the frames lead.
    destinations: FrameDestinations,
    /// The note that a feature gave to a pause, with the number of that pause (DEBUGRUN-060).
    pause_note: Option<(u64, MarkNote)>,
}

impl EventEmitter<ChosenFrame> for DebugService {}

impl EventEmitter<DebuggedExpression> for DebugService {}

impl EventEmitter<DebuggedModule> for DebugService {}

impl EventEmitter<DebuggedProgramEvent> for DebugService {}

impl EventEmitter<DebuggedVariables> for DebugService {}

impl EventEmitter<FinishedPlan> for DebugService {}

impl DebugService {
    /// Returns the service of `app`, which has none until it is needed. From then on the service ends its debugger when Rustide exits, as one of the works
    /// of the exit, so that no debugger is left running when the exit is over (EXITING-014), and once more when the application goes in a way that is no
    /// exit.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainDebug>() {
            return main.0.clone();
        }
        let service = app.new(|context| {
            let quit = context.on_app_quit(|this: &mut Self, quit_context| {
                this.end_everything(quit_context);
                async {}
            });
            Self {
                output: None,
                last_written_in: None,
                runs: Vec::new(),
                group: ProgramGroup::new(),
                ended_hits: HashMap::new(),
                stop_count: 0,
                exception_breaks: None,
                last_end: None,
                outcomes: VecDeque::new(),
                thread_choices: 0,
                expression_count: 0,
                processor_clock: Arc::new(processor_time_of),
                _quit: quit,
            }
        });
        app.set_global(MainDebug(service.clone()));
        // The output comes with the first session, and the user can switch its permission on before (DEBUGRUN-082).
        AgentPermissions::need_for_reading(app, &READ_PROGRAM_OUTPUT);
        let ended = service.clone();
        let finish: ExitFinisher = Rc::new(move |finish_app| {
            ended.update(finish_app, Self::end_everything);
            Task::ready(Ok(()))
        });
        if let Err(error) = register_exit_work(app, ExitWork { name: "Debugging", limit: ENDING_PATIENCE, finish }) {
            tracing::warn!(%error, "the debugger is ended only at the very end when Rustide exits");
        }
        service
    }

    /// Returns the service of `app` when something has needed it already, for what only follows the session.
    pub(crate) fn existing(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainDebug>().map(|main| main.0.clone())
    }

    /// Returns how far the session is, by which commands are enabled and which the state `debug.session` tells: stopped without a session
    /// (DEBUGRUN-075, DEBUGRUN-076).
    pub fn phase(app: &App) -> DebugPhase {
        app.try_global::<MainDebug>().and_then(|main| main.0.read(app).session()).map_or(DebugPhase::Stopped, phase_of)
    }

    /// Returns whether [`DebugService::stop`] has something to stop: a session, or a debugger that is still being started for one (DEBUGRUN-085).
    pub fn can_stop(app: &App) -> bool {
        app.try_global::<MainDebug>().is_some_and(|main| !main.0.read(app).runs.is_empty())
    }

    /// Returns whether [`Self::check_frame_file`] lets the one with `access` be told of a frame in the file at `path`. Without a session an agent is told of
    /// none.
    pub(crate) fn may_be_told_of_frame(app: &App, path: &Path, access: &FileAccess) -> bool {
        let service = app.try_global::<MainDebug>().map(|main| main.0.read(app));
        service.map_or_else(|| access.is_unrestricted(), |debug| debug.check_frame_file(path, access).is_ok())
    }

    /// Returns whether [`DebugService::pause`] has something to pause: a program of the session that runs, whichever is the current one (DEBUGRUN-154).
    pub fn can_pause(app: &App) -> bool {
        let is_running = |run: &DebugRun| run.session.has_begun() && *run.session.state() == DebugSessionState::Running;
        app.try_global::<MainDebug>().is_some_and(|main| main.0.read(app).runs.iter().any(is_running))
    }

    /// Returns whether [`DebugService::resume`] has something to let run on: a program of the session that is paused, whichever is the current one
    /// (DEBUGRUN-165).
    pub fn can_resume(app: &App) -> bool {
        let is_paused = |run: &DebugRun| run.session.has_begun() && matches!(run.session.state(), DebugSessionState::Paused { .. });
        app.try_global::<MainDebug>().is_some_and(|main| main.0.read(app).runs.iter().any(is_paused))
    }

    /// Returns the names of the projects whose programs are being debugged, for what has to name them; none while there is no session, which includes the
    /// time in which its debugger is being started (DEBUGRUN-028).
    pub(crate) fn debugged_names(app: &App) -> Vec<String> {
        let runs = app.try_global::<MainDebug>().map(|main| &main.0.read(app).runs);
        runs.into_iter().flatten().filter(|run| run.session.has_begun()).map(|run| run.name.clone()).collect()
    }

    /// Returns the service of `app`, or `None` when nothing has needed it yet, for what is only drawn or read.
    pub fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainDebug>().map(|main| main.0.clone())
    }

    /// Returns the programs of the session in the order of their start; none without a session (DEBUGRUN-164).
    pub fn programs(&self) -> Vec<DebuggedProgram> {
        let begun = self.runs.iter().filter(|run| run.session.has_begun());
        let listed = begun.map(|run| DebuggedProgram {
            start_number: run.number,
            project: run.project.clone(),
            name: run.name.clone(),
            path: run.path.clone(),
            process_id: run.session.process_id(),
            process_name: run.session.process_name().map(str::to_owned),
            phase: phase_of(&run.session),
            pause_reason: if let DebugSessionState::Paused { reason, .. } = run.session.state() { Some(*reason) } else { None },
            is_current: run.number == self.group.current(),
            has_unseen_stop: self.group.is_unseen(run.number),
        });
        listed.collect()
    }

    /// Makes the program with the process `process_id` the current one (DEBUGRUN-153). Nothing changes when it is that already.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and [`DebugServiceError::NoSuchProgram`] when no debugged program has that process.
    pub fn choose_program(&mut self, process_id: u32, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let number = self.number_of_process(process_id)?;
        let before = self.group.current();
        if number == before {
            return Ok(());
        }
        let chosen_for = CommandDispatcher::origin(context);
        if let Some(run) = self.run_of_mut(number) {
            run.let_run_for = chosen_for;
        }
        self.group.show(number);
        self.follow_choice(before, context);
        Ok(())
    }

    /// Asks the debugger of the program with the process `process_id` to let go of it. The program then runs on by itself, and the others stay debugged
    /// (DEBUGRUN-161). What the debugger refuses is told to the user.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::choose_program`] returns in the same cases, and what [`DebugSession::detach`] returns when the program was not started yet.
    pub fn detach_program(&mut self, process_id: u32, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let number = self.number_of_process(process_id)?;
        let Some(run) = self.run_of_mut(number) else { return Err(DebugServiceError::NoSuchProgram { process_id }) };
        let step = run.session.detach()?;
        run.is_detaching = true;
        self.apply(number, step, context);
        Ok(())
    }

    /// Ends the program with the process `process_id` and its debugger at once. The others stay debugged (DEBUGRUN-161).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::choose_program`] returns in the same cases.
    pub fn terminate_program(&mut self, process_id: u32, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let number = self.number_of_process(process_id)?;
        let Some(run) = self.run_of_mut(number) else { return Err(DebugServiceError::NoSuchProgram { process_id }) };
        run.is_terminated = true;
        let step = run.session.stop();
        self.apply(number, step, context);
        Ok(())
    }

    /// Asks the debuggers to let go of all programs, which then run on by themselves; the session ends with the last one (DEBUGRUN-166). What a debugger
    /// refuses is told to the user, and its program stays debugged.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::detach`] returns when a program was not started yet. No program is
    /// let go of then.
    pub fn detach_all(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if self.session().is_none() {
            return Err(DebugServiceError::NoSession);
        }
        let is_starting = |run: &&DebugRun| !run.session.has_begun() || *run.session.state() == DebugSessionState::Starting;
        if let Some(starting) = self.runs.iter().find(is_starting) {
            return Err(DebugSessionError::NotRunning { state: starting.session.state().clone() }.into());
        }
        let mut steps = Vec::new();
        for run in &mut self.runs {
            steps.push((run.number, run.session.detach()?));
            run.is_detaching = true;
        }
        for (number, step) in steps {
            self.apply(number, step, context);
        }
        Ok(())
    }

    /// Ends all programs of the session at once and without a question, and the session with them (DEBUGRUN-166).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session.
    pub fn terminate_all(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if self.session().is_none() {
            return Err(DebugServiceError::NoSession);
        }
        for run in &mut self.runs {
            run.is_terminated = true;
        }
        self.end_everything(context);
        Ok(())
    }

    /// Makes all programs of a session pause when one of them stops, or only that one, from the next stop on (DEBUGRUN-154).
    pub const fn set_breaks_together(&mut self, breaks_together: bool) {
        self.group.set_breaks_together(breaks_together);
    }

    /// Returns how often [`Self::stop`] or [`Self::end_everything`] has ended a session or a start. Whoever still has programs to start for a session starts
    /// none of them once this has changed (DEBUGRUN-159).
    pub const fn stop_count(&self) -> u64 {
        self.stop_count
    }

    /// Returns the number of the pause that the program is in, counted from one within the session, with what the debugger has told of the calls of
    /// the current thread so far, the newest first; `None` while the program is not paused. The choice of another thread counts as another pause here, because
    /// everything about the calls is another one then (DEBUGRUN-168); the state `debug.session` counts the stops alone. The observers of the service are told
    /// when the debugger has listed the calls, so a feature that shows where the program is needs to ask the debugger nothing (DEBUGRUN-044, DEBUGRUN-050).
    pub fn paused_frames(&self) -> Option<(u64, &PausedFrames)> {
        let session = self.session()?;
        matches!(session.state(), DebugSessionState::Paused { .. }).then(|| (self.view_number(session), session.frames()))
    }

    /// Returns the number of the start of the current program and its current thread, if the debugger has named one; `None` while the program is not paused
    /// (DEBUGRUN-011, DEBUGRUN-167).
    pub fn paused_thread(&self) -> Option<(u64, Option<DebuggedThreadId>)> {
        let run = self.shown_run()?;
        matches!(run.session.state(), DebugSessionState::Paused { .. }).then(|| (run.number, run.session.current_thread()))
    }

    /// Returns the threads of the paused program in the order in which the debugger lists them; none while the program is not paused, and until somebody has
    /// had them listed with [`Self::list_threads`]. The names are what the program holds, so whoever tells an agent of them asks for the permission
    /// [`READ_PROGRAM_OUTPUT`] (DEBUGRUN-168).
    pub fn threads(&self) -> impl ExactSizeIterator<Item = PausedThread<'_>> {
        let session = self.session();
        let (current, stopped) = (session.and_then(DebugSession::current_thread), session.and_then(DebugSession::stopped_thread));
        session.map_or_default(DebugSession::listed_threads).iter().map(move |thread| PausedThread {
            id: thread.id,
            name: &thread.name,
            is_current: current == Some(thread.id),
            is_stopped: stopped == Some(thread.id),
        })
    }

    /// Has the debugger list the threads of the paused program, once in each pause and only when its calls are known. The observers are told when they are
    /// there. Whoever shows threads calls this whenever the service tells of a change (DEBUGRUN-168).
    pub fn list_threads(&mut self, context: &mut Context<'_, Self>) {
        if self.session().is_some_and(DebugSession::should_list_threads)
            && let Err(error) = self.command(DebugSession::list_threads, context)
        {
            tracing::debug!(%error, "the threads were not asked for");
        }
    }

    /// Makes `thread_id` the current thread of the paused program until it runs on, whose calls the debugger lists then (DEBUGRUN-168). Everything about the
    /// calls counts as that of another pause from now on. Nothing changes when it is the current thread already.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::choose_thread`] returns when the thread cannot be chosen.
    pub fn choose_thread(&mut self, thread_id: DebuggedThreadId, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let run = self.current_run_mut().filter(|run| run.session.has_begun()).ok_or(DebugServiceError::NoSession)?;
        if run.session.current_thread() == Some(thread_id) {
            return Ok(());
        }
        let step = run.session.choose_thread(thread_id)?;
        run.thread_chosen_in = Some(run.session.pause_count());
        run.chosen_frame = None;
        run.pause_note = None;
        run.destinations = FrameDestinations::default();
        run.let_run_for = CommandDispatcher::origin(context);
        let number = run.number;
        self.thread_choices = self.thread_choices.saturating_add(1);
        self.apply(number, step, context);
        Ok(())
    }

    /// Returns whether somebody has chosen a thread in the pause that the program is in, also the one that it paused in (DEBUGRUN-168).
    pub fn is_thread_chosen(&self) -> bool {
        self.shown_run().is_some_and(|run| self.paused_thread().is_some() && run.thread_chosen_in == Some(run.session.pause_count()))
    }

    /// Returns the current call of the paused thread: the one that was chosen in this pause, or else the newest; `None` while the program is not paused and
    /// until the debugger has listed the calls (VARIABLES-060).
    pub fn current_frame(&self) -> Option<&CallFrame> {
        self.placed_current_frame().map(|(_, frame)| frame)
    }

    /// Returns the place of [`Self::current_frame`] among the calls of the paused thread, counted from zero for the newest (DEBUGRUN-112).
    pub fn current_frame_index(&self) -> Option<usize> {
        self.placed_current_frame().map(|(index, _)| index)
    }

    /// Makes the call at `index` of the paused thread, counted from zero for the newest, the current one until the program runs on (VARIABLES-060), and tells
    /// the subscribers so, also when it is the current one already (DEBUGRUN-112).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSuchFrame`] when the program is not paused or the debugger has listed no such call, and
    /// [`DebugServiceError::FrameWithoutSource`] when the debugger knows no source of the call. The current call stays what it was then.
    pub fn choose_frame(&mut self, index: usize, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let Some((_, PausedFrames::Listed { frames, .. })) = self.paused_frames() else { return Err(DebugServiceError::NoSuchFrame) };
        if frames.get(index).ok_or(DebugServiceError::NoSuchFrame)?.source.is_none() {
            return Err(DebugServiceError::FrameWithoutSource);
        }
        if let Some(run) = self.current_run_mut() {
            run.chosen_frame = Some((run.session.pause_count(), index));
            context.emit(ChosenFrame { index, chosen_for: CommandDispatcher::origin(context) });
            context.notify();
        }
        Ok(())
    }

    /// Checks whether the one with `access` may be told of a frame of the pause whose source is the file at `path`, as the debugger writes it (DEBUGRUN-117).
    /// Everybody but an agent may. An agent may when the path leads into a folder that it may use. As long as nobody has found out where it leads, and always
    /// for a path that is not that of an ordinary file on this computer, it counts as outside. This asks no disk.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that an agent gets that wants to use the file (MCPOPTIONS-059). It says that there is such a frame, so whoever only
    /// tells of frames leaves the frame out instead.
    pub fn check_frame_file(&self, path: &Path, access: &FileAccess) -> Result<(), String> {
        access.check_told_file(path, self.frame_destination(path))
    }

    /// Returns where the file at `path`, the source of a frame of the last pause as the debugger writes it, was found to lead in that pause; `None` as long as
    /// that is not known, and always for a path that is not that of an ordinary file on this computer. The observers are told when it is found out. A feature
    /// that keeps the place of a frame longer than the pause lasts keeps this with it, and asks [`FileAccess::check_told_file`] before it tells an agent of it
    /// (DEBUGRUN-117).
    pub fn frame_destination(&self, path: &Path) -> Option<&PathDestination> {
        self.current_run().and_then(|run| run.destinations.of(run.session.pause_count(), path))
    }

    /// Returns the name of the module that the calls of the paused thread call `module_id` ([`DebugSession::module_name`], DEBUGRUN-050).
    pub fn module_name(&self, module_id: &str) -> Option<&str> {
        self.session()?.module_name(module_id)
    }

    /// Asks the debugger for the groups of variables that the call `frame_id` of the paused program can see (VARIABLES-010). The answer comes as
    /// [`DebuggedVariables::Scopes`].
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::list_scopes`] returns when the program is not paused.
    pub fn list_scopes(&mut self, frame_id: CallFrameId, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.command(|session| session.list_scopes(frame_id), context)
    }

    /// Asks the debugger for variables of `set`: at most `count` of them, or all for zero, after the first `first` (VARIABLES-061). It can run code of the
    /// program to answer, the properties of an object (VARIABLES-071). The answer comes as [`DebuggedVariables::Members`].
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::list_variables`] returns when the program is not paused.
    pub fn list_variables(&mut self, set: VariableSetId, first: u32, count: u32, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.command(|session| session.list_variables(set, first, count), context)
    }

    /// Cancels what was asked with [`Self::list_scopes`] and [`Self::list_variables`] and has no answer yet: none comes then (DEBUGRUN-027). Nothing happens
    /// without a session.
    pub fn cancel_variables(&mut self) {
        if let Some(run) = self.current_run_mut() {
            run.session.cancel_variables();
        }
    }

    /// Has `expression` evaluated in the current call of the paused program, which can run code of the program (IMMEDIATE-003), and returns the number of the
    /// evaluation, which no other one gets. What comes of it is emitted as a [`DebuggedExpression`] with that number.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, what [`DebugSession::evaluate`] returns when the program is not paused or works on an
    /// expression, and [`DebugServiceError::CallsNotListed`] when there is no current call. The debugger is asked nothing then.
    pub fn evaluate(&mut self, expression: String, context: &mut Context<'_, Self>) -> Result<u64, DebugServiceError> {
        let call = self.current_call()?;
        self.evaluate_in(call, expression, context)
    }

    /// Returns the current call of the paused program, for [`Self::evaluate_in`].
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, [`DebugServiceError::Session`] when the program is not paused, and
    /// [`DebugServiceError::CallsNotListed`] when there is no current call.
    pub fn current_call(&self) -> Result<PausedCall, DebugServiceError> {
        let (start, pause) = self.current_pause()?;
        let frame_id = self.current_frame().map(|frame| frame.id).ok_or(DebugServiceError::CallsNotListed)?;
        Ok(PausedCall { start, pause, frame_id })
    }

    /// Has `expression` evaluated as [`Self::evaluate`] does, in `call`, whichever call is the current one by now.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, [`DebugServiceError::PauseOver`] when the program is in another pause than `call`, and what
    /// [`DebugSession::evaluate`] returns when the program is not paused or works on an expression. The debugger is asked nothing then.
    pub fn evaluate_in(&mut self, call: PausedCall, expression: String, context: &mut Context<'_, Self>) -> Result<u64, DebugServiceError> {
        self.check_pause(call)?;
        let number = self.expression_count.saturating_add(1);
        self.command(|asked| asked.evaluate(number, expression, call.frame_id), context)?;
        self.expression_count = number;
        Ok(number)
    }

    /// Gives up the evaluation that [`Self::evaluate`] began, and returns whether there was one: nothing is emitted of what comes of it. What it has changed
    /// stays, so the values of the program are asked for again.
    pub fn cancel_evaluation(&mut self, context: &mut Context<'_, Self>) -> bool {
        let has_given_up = self.current_run_mut().is_some_and(|run| run.session.cancel_expression());
        if has_given_up {
            context.emit(DebuggedVariables::Outdated);
        }
        has_given_up
    }

    /// Returns the statement that `call` is at, as the path of its file and the line and the column, both counted from zero in the text that the file had when
    /// the program paused; `None` when the debugger knows no source of the call.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, [`DebugServiceError::Session`] when the program is not paused, and
    /// [`DebugServiceError::PauseOver`] when it is in another pause than `call`.
    pub(crate) fn statement_of(&self, call: PausedCall) -> Result<Option<(PathBuf, u32, u32)>, DebugServiceError> {
        let place_of = |frame: &CallFrame| {
            let source = frame.source.as_ref()?;
            Some((PathBuf::from(&source.path), frame.line.checked_sub(1)?, frame.column.saturating_sub(1)))
        };
        Ok(self.frame_of(call)?.and_then(place_of))
    }

    /// Returns what the debugger told of `call`; `None` when it has not listed it.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::statement_of`] returns.
    pub(crate) fn frame_of(&self, call: PausedCall) -> Result<Option<&CallFrame>, DebugServiceError> {
        self.check_pause(call)?;
        let Some((_, PausedFrames::Listed { frames, .. })) = self.paused_frames() else { return Ok(None) };
        Ok(frames.iter().find(|frame| frame.id == call.frame_id))
    }

    /// Has the debugger carry out `plan` in `call`, one after the other with everything else that it evaluates (EXPREAD-013). A [`FinishedPlan`] with `number`
    /// is emitted once when it ends. Whoever calls this has checked the plan.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::statement_of`] returns, and what [`DebugSession::evaluate_plan`] returns when the program is about to run on. The plan is not taken
    /// then, and nothing is emitted.
    pub(crate) fn evaluate_plan(
        &mut self,
        call: PausedCall,
        number: u64,
        plan: EvaluationStep,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DebugServiceError> {
        self.check_pause(call)?;
        self.command(|session| session.evaluate_plan(number, plan, call.frame_id), context)
    }

    /// Withdraws the plan `number` if nothing of it has run yet, which its end then says.
    pub(crate) fn withdraw_plan(&mut self, number: u64, context: &mut Context<'_, Self>) {
        // The plans of a program that is not the current one any more have ended (DEBUGRUN-153).
        if let Some(run) = self.current_run_mut() {
            let (start, step) = (run.number, run.session.withdraw_plan(number));
            self.apply(start, step, context);
        }
    }

    /// Returns whether the program of the start `number` is still debugged, as the current one or beside it.
    pub(crate) fn has_program(&self, number: u64) -> bool {
        self.run_of(number).is_some()
    }

    /// Checks that the program is in the pause of `call`.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::statement_of`] returns.
    pub(crate) fn check_pause(&self, call: PausedCall) -> Result<(), DebugServiceError> {
        if self.current_pause()? == (call.start, call.pause) { Ok(()) } else { Err(DebugServiceError::PauseOver) }
    }

    /// Returns the name of the project whose program is debugged; `None` without a session.
    pub fn program_name(&self) -> Option<&str> {
        self.shown_run().map(|run| run.name.as_str())
    }

    /// Returns how long the program took to the pause that it is in, from the step or the Continue before it; `None` when there is no such time
    /// ([`DebugSession::elapsed_time`], DEBUGRUN-042).
    pub fn elapsed_time(&self) -> Option<Duration> {
        self.session()?.elapsed_time()
    }

    /// Returns the exception that the program is paused at, or why the debugger did not tell it, as a sentence for the user; `None` while the program is not
    /// paused at one, until the debugger has answered (DEBUGRUN-060, DEBUGRUN-125), and while another thread than the one that threw it is the current one. It
    /// is what the program holds, so whoever tells an agent of it asks for the permission [`READ_PROGRAM_OUTPUT`].
    pub fn thrown_exception(&self) -> Option<Result<&ThrownException, &str>> {
        let session = self.session().filter(|session| !session.has_chosen_thread())?;
        session.exception().map(Ok).or_else(|| session.untold_exception().map(Err))
    }

    /// Returns what the debugger said of the pause that the program is in, if anything. It can hold the message of an exception, so an agent needs the
    /// permission [`READ_PROGRAM_OUTPUT`] for it (DEBUGRUN-082).
    pub fn pause_text(&self) -> Option<&str> {
        if let DebugSessionState::Paused { text, .. } = self.session()?.state() { text.as_deref() } else { None }
    }

    /// Returns the note that a feature gave to the pause that the program is in (DEBUGRUN-060).
    pub fn pause_note(&self) -> Option<&MarkNote> {
        self.paused_frames()?;
        let run = self.current_run()?;
        run.pause_note.as_ref().filter(|(given_in, _)| *given_in == run.session.pause_count()).map(|(_, note)| note)
    }

    /// Gives the pause that the program is in the note `note`, in place of the one before, or takes that away, and tells the observers when it is another one.
    /// Nothing happens while the program is not paused.
    pub fn set_pause_note(&mut self, note: Option<MarkNote>, context: &mut Context<'_, Self>) {
        if self.paused_frames().is_none() || self.pause_note() == note.as_ref() {
            return;
        }
        if let Some(run) = self.current_run_mut() {
            run.pause_note = note.map(|given| (run.session.pause_count(), given));
            context.notify();
        }
    }

    /// Returns on whose behalf a feature opens the file in which the program has paused (DEBUGRUN-081): in a session that was begun for an agent, the one for
    /// whom the program was let run last, and in every other session the one it was begun for, whoever stepped since. Without a session it is Rustide.
    pub fn pauses_for(&self) -> CommandOrigin {
        self.current_run().map_or(CommandOrigin::Rustide, |run| match run.begun_for {
            CommandOrigin::Agent(_) => run.let_run_for,
            CommandOrigin::User | CommandOrigin::Rustide => run.begun_for,
        })
    }

    /// Returns how far the session of the start `number` has come; `None` when that start has no session and is not the one whose session ended last.
    pub fn progress_of(&self, number: u64) -> Option<DebugProgress> {
        if let Some(run) = self.run_of(number) {
            return Some(match run.session.state() {
                // A debugger that was not given the program yet knows nothing of it, whatever it says.
                _ if !run.session.has_begun() => DebugProgress::Starting,
                DebugSessionState::Starting => DebugProgress::Starting,
                DebugSessionState::Running | DebugSessionState::Paused { .. } | DebugSessionState::Ended(_) => {
                    DebugProgress::Running { process_id: run.session.process_id() }
                }
            });
        }
        self.outcomes.iter().find(|(ended, _)| *ended == number).map(|(_, progress)| progress.clone())
    }

    /// Begins the session of `start`: chooses the output "Debug", which the first session brings, starts the debugger and hands it the program
    /// (DEBUGRUN-020, DEBUGRUN-025). The state shows the session once the debugger has taken up the conversation.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::SessionExists`] when there is a session, and [`DebugServiceError::DebuggerStarting`] when the debugger of one is
    /// being started. No debugger is started then.
    pub fn begin(&mut self, start: DebugStart, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if let Some(run) = self.current_run() {
            let state = run.session.state().name();
            return Err(if run.session.has_begun() { DebugServiceError::SessionExists { state } } else { DebugServiceError::DebuggerStarting });
        }
        self.outcomes.clear();
        self.ended_hits.clear();
        let breakpoints = BreakpointService::begin_session(context);
        self.launch(start, breakpoints, context);
        Ok(())
    }

    /// Begins to debug the program of `start` in the session that there is, beside its other programs (DEBUGRUN-152), or begins a session when there is none.
    /// The program gets the breakpoints and the exceptions that the others have (DEBUGRUN-157), and runs to `place` from its start if one is given.
    pub fn begin_beside(&mut self, start: DebugStart, place: Option<&RunPlace>, context: &mut Context<'_, Self>) {
        let number = start.number;
        let breakpoints = if self.runs.is_empty() { BreakpointService::begin_session(context) } else { BreakpointService::told_breakpoints(context) };
        if self.runs.is_empty() {
            self.outcomes.clear();
            self.ended_hits.clear();
        }
        self.launch(start, breakpoints, context);
        if let Some(wanted) = place {
            self.head_for(number, wanted, context);
        }
    }

    /// Begins the session of `start` as [`Self::begin`] does, whose program runs to `place` from its start (DEBUGRUN-120).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::begin`] returns in the same cases.
    pub fn begin_to(&mut self, start: DebugStart, place: &RunPlace, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let number = start.number;
        self.begin(start, context)?;
        self.head_for(number, place, context);
        Ok(())
    }

    /// Gives the program that was begun a moment ago, the last one, the variables too that are in `environment` once its debugger was started. Nothing happens
    /// when no debugger is being started.
    pub fn set_late_environment(&mut self, environment: LateEnvironment) {
        if let Some(run) = self.runs.last_mut() {
            run.session.set_late_environment(environment);
        }
    }

    /// Makes the program of the session, and of every later one, pause at the exceptions of `breaks` in place of those told before (DEBUGRUN-065). The
    /// debugger of a session is told at once. What it refuses is told in the status bar.
    pub fn set_exception_breaks(&mut self, breaks: ExceptionBreaks, context: &mut Context<'_, Self>) {
        if self.exception_breaks.as_ref() == Some(&breaks) {
            return;
        }
        for number in self.numbers() {
            self.tell_session(number, |session| session.set_exception_breaks(breaks.clone()), context);
        }
        self.exception_breaks = Some(breaks);
    }

    /// Asks the debugger to let the paused program run on (DEBUGRUN-075), and all others that are paused. When another program has stopped by itself and was
    /// not shown yet, nothing runs, and that one is the current one now (DEBUGRUN-156). So it is with [`Self::run_to`] and [`Self::step`]. Unlike these it also
    /// lets the others run on while the current program runs already (DEBUGRUN-165).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::resume`] returns when no program is paused.
    pub fn resume(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let is_current_paused = self.session().is_some_and(|session| matches!(session.state(), DebugSessionState::Paused { .. }));
        if !is_current_paused && self.views().iter().any(ProgramView::stands_still) {
            self.resume_others(context);
            return Ok(());
        }
        self.let_run(None, DebugSession::resume, None, context)
    }

    /// Asks the debugger to let the paused program run on until it comes to `place`, which is forgotten as soon as the program pauses anywhere
    /// (DEBUGRUN-120). It pauses there as after a step. The place is no breakpoint, and nothing lists it.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::run_to`] returns when the session cannot do it.
    pub fn run_to(&mut self, place: &RunPlace, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let destination = destination_of(place, context);
        let for_others = destination.clone();
        self.let_run(None, |session| session.run_to(destination), Some(&for_others), context)
    }

    /// Asks the debugger to pause the running program (DEBUGRUN-024). In a session of several programs all that run are paused, and the one that was started
    /// first is the current one (DEBUGRUN-154).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::pause`] returns when no program runs.
    pub fn pause(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let before = self.group.current();
        let running = if self.group.has_several() { self.group.hold_all(&self.views()) } else { Vec::new() };
        if running.is_empty() {
            return self.command(DebugSession::pause, context);
        }
        for number in running {
            let asked = self.run_of_mut(number).map(|run| run.session.pause());
            if let Some(Ok(step)) = asked {
                self.apply(number, step, context);
            }
        }
        self.follow_choice(before, context);
        Ok(())
    }

    /// Asks the debugger to let the paused program take a step of `kind` (DEBUGRUN-030).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::step`] returns when the session cannot do it.
    pub fn step(&mut self, kind: DebugStepKind, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.let_run(Some(kind), |session| session.step(kind), None, context)
    }

    /// Sets the breakpoints of `source` that are on to `breakpoints`, in place of the file's earlier ones. Nothing happens when no debugger is there.
    pub(crate) fn set_breakpoints(&mut self, source: &SourceFile, breakpoints: &[LineBreakpoint], context: &mut Context<'_, Self>) {
        for number in self.numbers() {
            self.tell_session(number, |session| session.set_breakpoints(source.clone(), breakpoints.to_vec()), context);
        }
    }

    /// Returns what the debugger says of the breakpoint that was set on `line` of the file at `path`; `None` when there is no debugger or none was set there.
    /// Of several programs it is one in which the breakpoint is bound, or else the current one (DEBUGRUN-157).
    pub(crate) fn breakpoint_binding(app: &App, path: &Path, line: u32) -> Option<BreakpointBinding> {
        let service = app.try_global::<MainDebug>()?.0.read(app);
        let path = path.to_string_lossy();
        let binding_in = |run: &DebugRun| run.session.breakpoint_on(&path, line).map(|breakpoint| breakpoint.binding.clone());
        let is_bound = |binding: &BreakpointBinding| matches!(binding, BreakpointBinding::Bound { .. });
        service.runs.iter().filter_map(binding_in).find(is_bound).or_else(|| service.current_run().and_then(binding_in))
    }

    /// Returns how often each breakpoint was hit in the programs of the session together, also in those that have ended (DEBUGRUN-157).
    pub(crate) fn breakpoint_hits(&self) -> HashMap<BreakpointId, u64> {
        let mut hits = if self.runs.is_empty() { HashMap::new() } else { self.ended_hits.clone() };
        for (id, count) in self.runs.iter().flat_map(|run| run.session.hit_counts()) {
            add_hits(&mut hits, id, count);
        }
        hits
    }

    /// Returns the path of each source file that has breakpoints, with the numbers of [`DebugSession::breakpoint_changes`] of all programs, each with that of
    /// its start: they are other ones whenever a debugger has said something of the breakpoints there.
    pub(crate) fn breakpoint_changes(&self) -> BTreeMap<String, Vec<(u64, u64)>> {
        let mut changes: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
        for run in &self.runs {
            for (path, change) in run.session.breakpoint_changes() {
                changes.entry(path.to_owned()).or_default().push((run.number, change));
            }
        }
        changes
    }

    /// Returns the breakpoints that have taken effect in one of the programs and are to be switched off for that ([`DebugSession::spent_breakpoints`]).
    pub(crate) fn spent_breakpoints(&self) -> BTreeSet<BreakpointId> {
        self.runs.iter().flat_map(|run| run.session.spent_breakpoints()).collect()
    }

    /// Ends the session, the debugger and the program at once and without a question (DEBUGRUN-022), or gives up the start whose debugger is still being
    /// started (DEBUGRUN-085).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] when there is no session and no debugger is being started.
    pub fn stop(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if self.runs.is_empty() {
            return Err(DebugServiceError::NoSession);
        }
        self.end_everything(context);
        Ok(())
    }

    /// Ends the session with all its programs and debuggers at once, also a debugger that is still being started: nothing of them stays behind (DEBUGRUN-026).
    pub fn end_everything(&mut self, context: &mut Context<'_, Self>) {
        if self.runs.is_empty() {
            return;
        }
        self.stop_count = self.stop_count.saturating_add(1);
        self.group.end();
        let current = self.group.current();
        // The current one goes last, so that no other one is shown for a moment, and the session has ended as that one has.
        let others = self.numbers().into_iter().filter(|number| *number != current);
        for number in others.chain([current]) {
            self.tell_session(number, DebugSession::stop, context);
        }
    }

    /// Returns what tells the processor time of a process, and nothing of one that has ended. It asks the operating system, so it is called in the background.
    pub fn processor_clock(&self) -> ProcessorClock {
        Arc::clone(&self.processor_clock)
    }

    /// Makes `clock` tell the processor time of the debugged programs from now on, in place of the operating system (DEBUGRUN-130).
    pub fn set_processor_clock(&mut self, clock: ProcessorClock) {
        self.processor_clock = clock;
    }

    /// Says `text` about the session as a warning: in the status bar, which agents read without a permission, and in the output "Debug".
    pub fn warn(&self, text: String, context: &mut Context<'_, Self>) {
        StatusMessage::set(context, text.clone());
        self.write(OutputLineKind::Warning, text);
    }

    /// Writes `text` about the session as a warning to the output "Debug" alone, for what does not need the user at the moment.
    pub fn write_warning(&self, text: String) {
        self.write(OutputLineKind::Warning, text);
    }

    /// Registers the states `debug.session` (DEBUGRUN-076), `debug.programs` (DEBUGRUN-164) and `debug.threads` (DEBUGRUN-168).
    ///
    /// # Errors
    ///
    /// Returns the identifier when one of the states is already registered.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let service = Self::global(app);
        let listed = service.clone();
        StateRegistry::register(
            app,
            "debug.programs",
            "The programs of the debugging session in the order of their start, none without a session. Each has the number of its start in debug.starts, the path and the name of the project, the path of the file that was started, its state (starting, running or paused) and whether it is the current program, which debug.session and everything else about the paused program is about. Once the debugger told it: the number and the name of the process. While paused: the reason. hasUnseenStop is there and true for a program that has stopped by itself while another one was shown: it becomes the current one when the session is to go on.",
            Rc::new(move |reader_app| listed.read(reader_app).programs_state()),
        )?;
        let of_threads = service.clone();
        StateRegistry::register(
            app,
            "debug.threads",
            "The threads of the current program while it is paused, in the order in which the debugger lists them, once it has done so: the number of each, its name when it has one, whether it is the current thread, whose calls are shown, and whether the program stopped in it. While the names are kept from AI agents, withheld says so instead and names the permission that the user can switch on.",
            Rc::new(move |reader_app| of_threads.read(reader_app).threads_state(reader_app)),
        )?;
        StateRegistry::register(
            app,
            "debug.session",
            "The debugging session, as its current program is (debug.programs lists all): its state (stopped, starting, running or paused). While there is a session: the number of its start in debug.starts, the path and the name of the project, how often the program has paused, and the program's process once the debugger told it. While running: isStandingStill, which is there and true only when the debugger says that the program runs but holds it still for good, so that only restarting or stopping helps. While paused: the reason (step, breakpoint, exception, break or entry), the thread, and what the debugger says about the pause, which can be the message of an exception: while it is kept from AI agents, withheld says so instead and names the permission that the user can switch on. Without a session: how the last one ended (exited, with the exit code unless an unhandled exception ended the program and the debugger did not tell its code, stopped, detached when the program runs on without the debugger, or debuggerFailed with the reason).",
            Rc::new(move |reader_app| service.read(reader_app).state(reader_app)),
        )
    }
}

impl DebugService {
    /// Returns the session; `None` while there is none, which includes the time in which its debugger is being started.
    fn session(&self) -> Option<&DebugSession> {
        self.shown_run().map(|run| &run.session)
    }

    /// Returns the number of the start of the session and that of the pause that its program is in.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and [`DebugServiceError::Session`] when the program is not paused.
    fn current_pause(&self) -> Result<(u64, u64), DebugServiceError> {
        let run = self.shown_run().ok_or(DebugServiceError::NoSession)?;
        match run.session.state() {
            DebugSessionState::Paused { .. } => Ok((run.number, self.view_number(&run.session))),
            state @ (DebugSessionState::Starting | DebugSessionState::Running | DebugSessionState::Ended(_)) => {
                Err(DebugSessionError::NotPaused { state: state.clone() }.into())
            }
        }
    }

    /// Returns the number that the present pause of `session`, that of the current program, has for whoever shows its calls ([`Self::paused_frames`]).
    const fn view_number(&self, session: &DebugSession) -> u64 {
        self.group.pause_number(session.pause_count()).saturating_add(self.thread_choices)
    }

    /// Returns the debugger and the current program of the session; `None` while there is no session.
    fn shown_run(&self) -> Option<&DebugRun> {
        self.current_run().filter(|run| run.session.has_begun())
    }

    /// Returns the current program with its debugger, also while that is being started.
    fn current_run(&self) -> Option<&DebugRun> {
        self.run_of(self.group.current())
    }

    /// Returns the current program with its debugger, to change it.
    fn current_run_mut(&mut self) -> Option<&mut DebugRun> {
        self.run_of_mut(self.group.current())
    }

    /// Returns the program of the start `number` with its debugger.
    fn run_of(&self, number: u64) -> Option<&DebugRun> {
        self.runs.iter().find(|run| run.number == number)
    }

    /// Returns the program of the start `number` with its debugger, to change it.
    fn run_of_mut(&mut self, number: u64) -> Option<&mut DebugRun> {
        self.runs.iter_mut().find(|run| run.number == number)
    }

    /// Returns the numbers of the starts of all programs, in order.
    fn numbers(&self) -> Vec<u64> {
        self.runs.iter().map(|run| run.number).collect()
    }

    /// Returns the number of the start of the program with the process `process_id`.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and [`DebugServiceError::NoSuchProgram`] when no debugged program has that process.
    fn number_of_process(&self, process_id: u32) -> Result<u64, DebugServiceError> {
        let mut begun = self.runs.iter().filter(|run| run.session.has_begun()).peekable();
        begun.peek().ok_or(DebugServiceError::NoSession)?;
        begun.find(|run| run.session.process_id() == Some(process_id)).map(|run| run.number).ok_or(DebugServiceError::NoSuchProgram { process_id })
    }

    /// Returns how the programs stand that have not ended.
    fn views(&self) -> Vec<ProgramView> {
        self.runs.iter().filter_map(DebugRun::view).collect()
    }

    /// Does what the programs of a session of several do together after something has happened to one of them (DEBUGRUN-153 to DEBUGRUN-156).
    fn settle(&mut self, context: &mut Context<'_, Self>) {
        if !self.group.has_several() {
            return;
        }
        let before = self.group.current();
        let actions = self.group.settle(&self.views());
        self.group.note_shown_pause(&self.views());
        for action in actions {
            match action {
                ProgramAction::Pause(number) => self.command_other(number, DebugSession::pause, context),
                ProgramAction::Resume(number) => self.command_other(number, DebugSession::resume, context),
                ProgramAction::Show(_) => self.follow_choice(before, context),
                ProgramAction::ForgetPlaces => {
                    for number in self.numbers() {
                        self.tell_session(number, DebugSession::cancel_destination, context);
                    }
                }
            }
        }
    }

    /// Runs `command`, which the user has not given, on the session of the start `number`. One that is not in a state for it any more needs it no longer.
    fn command_other(
        &mut self,
        number: u64,
        command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>,
        context: &mut Context<'_, Self>,
    ) {
        if let Some(Ok(step)) = self.run_of_mut(number).map(|run| command(&mut run.session)) {
            self.apply(number, step, context);
        }
    }

    /// Tells the session of the start `number` something with `telling`, and does what follows.
    fn tell_session(&mut self, number: u64, telling: impl FnOnce(&mut DebugSession) -> DebugSessionStep, context: &mut Context<'_, Self>) {
        if let Some(step) = self.run_of_mut(number).map(|run| telling(&mut run.session)) {
            self.apply(number, step, context);
        }
    }

    /// Takes that the current program is another one than that of the start `before`: nothing more is told of that one, and what was asked about its pause is
    /// given up; then everything is told of the present one (DEBUGRUN-153). Nothing happens when it is the same.
    fn follow_choice(&mut self, before: u64, context: &mut Context<'_, Self>) {
        if self.group.current() == before {
            return;
        }
        if let Some(left) = self.run_of_mut(before) {
            let was_told = left.told.leave();
            let step = left.session.leave();
            self.apply(before, step, context);
            if was_told {
                context.emit(DebuggedProgramEvent::SessionEnded);
            }
        }
        self.group.note_shown_pause(&self.views());
        self.tell_program(context);
        self.follow_frame_files(context);
        Self::tell(context);
    }

    /// Starts the debugger of `start`, whose program gets `breakpoints`, and adds the program to those of the session.
    fn launch(&mut self, start: DebugStart, breakpoints: Vec<(SourceFile, Vec<LineBreakpoint>)>, context: &mut Context<'_, Self>) {
        if self.output.is_none() {
            self.output = Some(OutputService::register_sensitive(context, DEBUG_OUTPUT, &READ_PROGRAM_OUTPUT).unwrap_or_else(|name| {
                tracing::error!("another feature has taken the output {name}, so what the debugger reports is shown nowhere");
                OutputText::new(OutputLimits::default())
            }));
        }
        OutputService::choose(context, DEBUG_OUTPUT);
        let DebugStart { number, project, name, launch, connect } = start;
        let (module_name, path) = (launch.module_name(), launch.program.clone());
        let (mut session, step) = DebugSession::start(DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT), launch);
        let set = self.exception_breaks.clone().map(|breaks| session.set_exception_breaks(breaks));
        let adapter_events = session.adapter_events();
        let following = context.spawn(async move |service, task_context| {
            while let Ok(event) = adapter_events.recv().await {
                if service.update(task_context, |this, update_context| this.take_event(number, event, update_context)).is_err() {
                    break;
                }
            }
        });
        let begun_for = CommandDispatcher::origin(context);
        if self.runs.is_empty() {
            self.thread_choices = 0;
        }
        self.group.add(number, self.current_run().map_or(0, |current| current.session.pause_count()));
        self.runs.push(DebugRun {
            _following: following,
            held_output: Vec::new(),
            standstill_look: None,
            number,
            project,
            name,
            path,
            is_terminated: false,
            is_detaching: false,
            module_name,
            session,
            told: ToldProgram::default(),
            has_run: false,
            begun_for,
            let_run_for: begun_for,
            let_run_before: None,
            thread_chosen_in: None,
            chosen_frame: None,
            destinations: FrameDestinations::default(),
            pause_note: None,
        });
        for (source, lines) in breakpoints {
            self.tell_session(number, |begun| begun.set_breakpoints(source, lines), context);
        }
        self.apply(number, step, context);
        if let Some(telling) = set {
            self.apply(number, telling, context);
        }
        Self::tell(context);
    }

    /// Makes the program of the start `number` run to `place` from its start.
    fn head_for(&mut self, number: u64, place: &RunPlace, context: &mut Context<'_, Self>) {
        let destination = destination_of(place, context);
        self.tell_session(number, |session| session.set_destination(destination), context);
    }

    /// Returns the current call of the paused thread and its place among the calls.
    fn placed_current_frame(&self) -> Option<(usize, &CallFrame)> {
        let (_, PausedFrames::Listed { frames, .. }) = self.paused_frames()? else { return None };
        let run = self.current_run()?;
        let chosen = run.chosen_frame.filter(|(chosen_in, _)| *chosen_in == run.session.pause_count());
        let index = chosen.map_or(0, |(_, index)| index);
        frames.get(index).map(|frame| (index, frame))
    }

    /// Tells the observers and the main window that the session changed.
    fn tell(context: &mut Context<'_, Self>) {
        refresh_main_window_overlays(context);
        context.notify();
    }

    /// Runs `command`, which lets the paused program run or take `step`, on the current program, and keeps for whom, until the debugger refuses it
    /// (DEBUGRUN-081). The others that are paused run on, to `place` if one is given, which counts for those that run too (DEBUGRUN-155). When one of them has
    /// stopped and was not shown yet, that is done instead (DEBUGRUN-156).
    fn let_run(
        &mut self,
        step: Option<DebugStepKind>,
        command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>,
        place: Option<&RunDestination>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DebugServiceError> {
        let let_run_for = CommandDispatcher::origin(context);
        let current = self.group.current();
        let is_standing = matches!(self.shown_run().and_then(DebugRun::view), Some(view) if view.stands_still());
        if is_standing && self.show_waiting(let_run_for, context) {
            return Ok(());
        }
        let run = self.current_run_mut().filter(|run| run.session.has_begun()).ok_or(DebugServiceError::NoSession)?;
        let mut steps = vec![(current, command(&mut run.session)?)];
        run.note_let_run(let_run_for);
        run.told.ask(step);
        self.group.let_go();
        // All are told before anything is done with what follows, so that none counts as one that stands while the others run on.
        for other in self.runs.iter_mut().filter(|other| other.number != current) {
            let told = match (other.session.state(), place) {
                (DebugSessionState::Paused { .. }, Some(destination)) => other.session.run_to(destination.clone()).ok(),
                (DebugSessionState::Paused { .. }, None) => other.session.resume().ok(),
                (DebugSessionState::Starting | DebugSessionState::Running, Some(destination)) => Some(other.session.set_destination(destination.clone())),
                (DebugSessionState::Starting | DebugSessionState::Running, None) | (DebugSessionState::Ended(_), _) => None,
            };
            if let Some(following) = told {
                if other.session.is_resuming() {
                    other.note_let_run(let_run_for);
                }
                steps.push((other.number, following));
            }
        }
        for (number, following) in steps {
            self.apply(number, following, context);
        }
        Ok(())
    }

    /// Lets the paused programs run on while the current one runs or is being started (DEBUGRUN-165). When one of them has stopped and was not shown yet, it
    /// is shown instead (DEBUGRUN-156).
    fn resume_others(&mut self, context: &mut Context<'_, Self>) {
        let let_run_for = CommandDispatcher::origin(context);
        if self.show_waiting(let_run_for, context) {
            return;
        }
        self.group.let_go();
        let mut steps = Vec::new();
        for run in self.runs.iter_mut().filter(|run| run.view().is_some_and(|view| view.stands_still())) {
            if let Ok(following) = run.session.resume() {
                run.note_let_run(let_run_for);
                steps.push((run.number, following));
            }
        }
        for (number, following) in steps {
            self.apply(number, following, context);
        }
    }

    /// Shows a program that has stopped by itself and was not shown yet, for `shown_for`, and returns whether there was one (DEBUGRUN-156).
    fn show_waiting(&mut self, shown_for: CommandOrigin, context: &mut Context<'_, Self>) -> bool {
        let before = self.group.current();
        if self.group.show_waiting().is_none() {
            return false;
        }
        if let Some(shown) = self.current_run_mut() {
            shown.let_run_for = shown_for;
        }
        self.follow_choice(before, context);
        true
    }

    /// Runs `command` on the session.
    fn command(
        &mut self,
        command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DebugServiceError> {
        let run = self.current_run_mut().filter(|run| run.session.has_begun()).ok_or(DebugServiceError::NoSession)?;
        let number = run.number;
        let step = command(&mut run.session)?;
        self.apply(number, step, context);
        Ok(())
    }

    /// Takes `event`, which the debugger of the start `number` reported.
    fn take_event(&mut self, number: u64, event: DebugAdapterEvent, context: &mut Context<'_, Self>) {
        self.tell_session(number, |session| session.handle_event(event), context);
    }

    /// Takes `answer`, which the debugger of the start `number` gave.
    fn take_answer(&mut self, number: u64, answer: DebugAnswer, context: &mut Context<'_, Self>) {
        self.tell_session(number, |session| session.handle_answer(answer), context);
    }

    /// Does what follows from `step` of the session of the start `number`: waits for the answers, writes to the output, and shows the new state.
    fn apply(&mut self, number: u64, step: DebugSessionStep, context: &mut Context<'_, Self>) {
        for pending in step.pending {
            context
                .spawn(async move |service, task_context| {
                    let answer = pending.answer().await;
                    if service.update(task_context, |this, update_context| this.take_answer(number, answer, update_context)).is_err() {
                        tracing::debug!("an answer of the debugger came after Rustide had let go of the debugging session");
                    }
                })
                .detach();
        }
        self.settle(context);
        if let Some(run) = self.run_of_mut(number) {
            run.settle_who_let_it_run();
        }
        if let Some(category) = step.held_output {
            self.wait_for_rest_of_line(number, category, context);
        }
        if step.should_look_for_standstill {
            self.wait_to_look_for_standstill(number, context);
        }
        for finished in step.finished_plans {
            context.emit(finished);
        }
        let mut has_changed = false;
        for event in step.events {
            has_changed |= self.take_session_event(number, event, context);
        }
        if has_changed {
            self.follow_state(number, context);
            self.follow_frame_files(context);
            Self::tell(context);
        }
    }

    /// Finds out in the background where the paths of the frames lead, once for each pause (DEBUGRUN-117). A path is a word of another program, so nothing is
    /// asked about one that is not that of an ordinary file on this computer (DEBUGRUN-081).
    fn follow_frame_files(&mut self, context: &Context<'_, Self>) {
        let Some((_, PausedFrames::Listed { frames, .. })) = self.paused_frames() else { return };
        let Some(run) = self.current_run() else { return };
        let (number, pause) = (run.number, run.session.pause_count());
        if run.destinations.is_of(pause) {
            return;
        }
        let told = frames.iter().filter_map(|frame| frame.source.as_ref()).map(|source| Path::new(&source.path));
        let paths: BTreeSet<PathBuf> = told.collect::<BTreeSet<&Path>>().into_iter().filter(|path| can_be_local_file(path)).map(Path::to_path_buf).collect();
        let finding = context.background_spawn(async move {
            let follow = |path: PathBuf| {
                let destination = PathDestination::of(&path);
                (path, destination)
            };
            paths.into_iter().map(follow).collect::<HashMap<_, _>>()
        });
        let following = context.spawn(async move |service, task_context| {
            let found = finding.await;
            let taking = service.update(task_context, |this, update_context| {
                if let Some(followed) = this.run_of_mut(number) {
                    followed.destinations.take(pause, found);
                    update_context.notify();
                }
            });
            if taking.is_err() {
                tracing::debug!("the paths of the frames were followed after Rustide had let go of the debugging session");
            }
        });
        if let Some(followed) = self.run_of_mut(number) {
            followed.destinations = FrameDestinations::following(pause, following);
        }
    }

    /// Shows the text that the program of the start `number` has written in `category` without a line end, unless more follows in time. A wait that began with
    /// an earlier piece of the text ends (DEBUGRUN-006).
    fn wait_for_rest_of_line(&mut self, number: u64, category: OutputCategory, context: &Context<'_, Self>) {
        let Some(run) = self.run_of_mut(number) else { return };
        let waiting = context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(HELD_OUTPUT_PATIENCE).await;
            let showing = service.update(task_context, |this, update_context| {
                this.tell_session(number, |session| session.show_held_output(category), update_context);
            });
            if showing.is_err() {
                tracing::debug!("text without a line end was to be shown after Rustide had let go of the debugging session");
            }
        });
        run.held_output.retain(|(held, _)| *held != category);
        run.held_output.push((category, waiting));
    }

    /// Looks after a while whether the program of the start `number` stands still because of the debugger. The program's processor time is read in the
    /// background. A wait that began earlier ends (DEBUGRUN-130).
    fn wait_to_look_for_standstill(&mut self, number: u64, context: &Context<'_, Self>) {
        let Some(run) = self.run_of_mut(number) else { return };
        run.standstill_look = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(STANDSTILL_LOOK_INTERVAL).await;
            let reading = service.update(task_context, |this, update_context| {
                let clock = Arc::clone(&this.processor_clock);
                let process_id = this.run_of(number).and_then(|looked_at| looked_at.session.process_id());
                update_context.background_spawn(async move { process_id.and_then(|id| clock(id)) })
            });
            let Ok(reading) = reading else { return };
            let processor_time = reading.await;
            let looking = service.update(task_context, |this, update_context| {
                this.tell_session(number, |session| session.look_for_standstill(processor_time), update_context);
            });
            if looking.is_err() {
                tracing::debug!("a program was to be looked at after Rustide had let go of the debugging session");
            }
        }));
    }

    /// Tells the user that the program of the start `number` stands still because of the debugger and what helps, or that it runs after all (DEBUGRUN-130).
    fn tell_standstill(&self, number: u64, context: &mut Context<'_, Self>) {
        let Some(run) = self.run_of(number) else { return };
        let name = &run.name;
        if run.session.is_standing_still() {
            let ways_out = "Restart starts it anew, and Stop Debugging ends it.";
            self.warn(format!("{name} was let run on but stands still, because the debugger does not let it go. {ways_out}"), context);
        } else {
            let text = format!("{name} does not stand still any more.");
            StatusMessage::set(context, text.clone());
            self.write(OutputLineKind::BuildMessage, text);
        }
    }

    /// Takes `event` of the session of the start `number`: writes to the output what it reports, and returns whether what the service tells its observers may
    /// have changed. What belongs to a pause is told of the current program alone (DEBUGRUN-153).
    fn take_session_event(&mut self, number: u64, event: DebugSessionEvent, context: &mut Context<'_, Self>) -> bool {
        let is_current = number == self.group.current();
        match event {
            // The frames of a pause and what the debugger says of breakpoints are part of what the service tells its observers (DEBUGRUN-044, BREAKPOINT-013).
            DebugSessionEvent::StateChanged => {
                if is_current {
                    self.tell_program(context);
                }
                return true;
            }
            DebugSessionEvent::FramesChanged | DebugSessionEvent::ThreadsChanged | DebugSessionEvent::BreakpointsChanged => return true,
            DebugSessionEvent::Output { category, text } => {
                self.write_program_text(number, category, &text);
                if is_current {
                    context.emit(DebuggedProgramEvent::Wrote { category, text });
                }
            }
            DebugSessionEvent::ModuleLoaded { path, symbol_status, .. } => {
                self.tell_module(number, &path, symbol_status.as_deref(), context);
                let status = symbol_status.map_or_else(String::new, |status| format!(" {}", in_one_line(&status)));
                self.write_about(number, OutputLineKind::BuildMessage, format!("Loaded {}.{status}", in_one_line(&path)));
            }
            DebugSessionEvent::ThreadEnded { thread_id } => {
                self.write_about(number, OutputLineKind::BuildMessage, format!("Thread {thread_id} has ended."));
            }
            DebugSessionEvent::MessageLeftOut { length } => {
                self.write_about(number, OutputLineKind::Warning, format!("A message of the debugger was too long ({length} bytes) and was left out."));
            }
            DebugSessionEvent::DeepMessageLeftOut => {
                self.write_about(number, OutputLineKind::Warning, "A message of the debugger was nested too deeply and was left out.".to_owned());
            }
            DebugSessionEvent::ExceptionChanged => {
                self.write_exception(number);
                return true;
            }
            DebugSessionEvent::StandstillChanged => {
                self.tell_standstill(number, context);
                return true;
            }
            DebugSessionEvent::CommandRefused { reason } => self.take_refusal(number, reason, context),
            DebugSessionEvent::BreakpointMessage { text } => self.write_about(number, OutputLineKind::BuildText, text),
            DebugSessionEvent::BreakpointFailed { part, reason } => {
                let failed = match part {
                    BreakpointPart::Condition => "The condition of a breakpoint could not be evaluated",
                    BreakpointPart::Message => "The message of a breakpoint could not be evaluated",
                };
                // Agents read the status bar without a permission, and the reason can repeat the expression and what the program holds (BREAKPOINT-083).
                StatusMessage::set(context, format!("{failed}, so the program is paused there. The output \"{DEBUG_OUTPUT}\" tells why."));
                self.write_about(number, OutputLineKind::Warning, format!("{failed}: {reason}"));
            }
            // An answer that comes when another program is the current one already is about nothing that is shown (AGENTS.md rule 25).
            DebugSessionEvent::ScopesListed { .. } | DebugSessionEvent::VariablesListed { .. } | DebugSessionEvent::VariablesCancelled if !is_current => {}
            DebugSessionEvent::ScopesListed { frame_id, scopes } => context.emit(DebuggedVariables::Scopes { frame_id, scopes }),
            DebugSessionEvent::VariablesListed { set, first, variables } => context.emit(DebuggedVariables::Members { set, first, variables }),
            DebugSessionEvent::VariablesCancelled => context.emit(DebuggedVariables::Cancelled),
            DebugSessionEvent::ExpressionEvaluated { number: evaluation, answer } => {
                let is_still_paused = !matches!(answer, ExpressionAnswer::RanOn | ExpressionAnswer::SessionEnded);
                context.emit(DebuggedExpression { number: evaluation, answer });
                if is_still_paused && is_current {
                    context.emit(DebuggedVariables::Outdated);
                }
            }
        }
        false
    }

    /// Takes that the debugger of the start `number` has refused something, as the sentence `reason` says. The user has asked something of the current program,
    /// so the status bar says it; what goes wrong with another one stands in the output "Debug" (DEBUGRUN-154). A program that was to be detached is named in
    /// the status bar whichever it is.
    fn take_refusal(&mut self, number: u64, reason: String, context: &mut Context<'_, Self>) {
        self.group.take_refusal(number);
        let is_detaching_refused = self.run_of(number).is_some_and(|run| run.is_detaching && !run.session.is_detaching());
        if is_detaching_refused && let Some(run) = self.run_of_mut(number) {
            run.is_detaching = false;
        }
        if is_detaching_refused {
            StatusMessage::set(context, self.named(number, reason));
        } else if number == self.group.current() {
            StatusMessage::set(context, reason);
        } else {
            self.write_about(number, OutputLineKind::Warning, reason);
        }
    }

    /// Tells the subscribers what is new about the current program and its session.
    fn tell_program(&mut self, context: &mut Context<'_, Self>) {
        let news = self.current_run_mut().map(|run| run.told.news(&run.session));
        for event in news.into_iter().flatten() {
            context.emit(event);
        }
    }

    /// Tells the subscribers that the program of the start `number` has loaded the module at `path`, of whose symbols the debugger says `symbol_status`.
    fn tell_module(&self, number: u64, path: &str, symbol_status: Option<&str>, context: &mut Context<'_, Self>) {
        let Some(run) = self.run_of(number) else { return };
        let file_name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        context.emit(DebuggedModule {
            path: PathBuf::from(path),
            has_symbols: symbol_status.and_then(has_symbols),
            is_program: run.module_name.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(file_name)),
            project_name: run.name.clone(),
        });
    }

    /// Writes the exception that the program of the start `number` paused at, once the debugger has told of it, or why it did not (DEBUGRUN-025, DEBUGRUN-125).
    fn write_exception(&self, number: u64) {
        let Some(session) = self.run_of(number).map(|run| &run.session) else { return };
        if let Some(reason) = session.untold_exception() {
            self.write_about(number, OutputLineKind::Warning, reason.to_owned());
        }
        let Some(details) = session.exception().map(|thrown| &thrown.details) else { return };
        let (type_name, source) = (in_one_line(&details.full_type_name), in_one_line(&details.source));
        let line = match &details.message {
            Some(message) => format!("Exception {type_name} in {source}: {message}"),
            None => format!("Exception {type_name} in {source}."),
        };
        self.write_about(number, OutputLineKind::BuildMessage, line);
    }

    /// Takes note that the program of the start `number` has run, or that its session has ended: then it says so in the output and in the status bar, keeps how
    /// the session ended, and lets go of it. The session of the user ends with the last program (DEBUGRUN-158).
    fn follow_state(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(run) = self.run_of_mut(number) else { return };
        let end = match run.session.state() {
            DebugSessionState::Starting => return,
            DebugSessionState::Running | DebugSessionState::Paused { .. } => {
                run.has_run = run.session.has_begun();
                return;
            }
            // It was no end of a program: the debugger had none (DEBUGRUN-076, DEBUGRUN-077).
            DebugSessionState::Ended(DebugSessionEnd::Exited { .. }) if !run.session.has_begun() => {
                DebugSessionEnd::DebuggerNotStarted { reason: "The debugger ended before it was given the program.".to_owned() }
            }
            DebugSessionState::Ended(end) => end.clone(),
        };
        let Some(ended) = self.runs.iter().position(|candidate| candidate.number == number).map(|index| self.runs.remove(index)) else { return };
        let ToldEnd { progress, kind, status, output } = ended.outcome(&end);
        if self.runs.is_empty()
            && let Some(last_end) = ended.session.has_begun().then(|| last_end_state(number, &end)).flatten()
        {
            self.last_end = Some(last_end);
        }
        for (id, count) in ended.session.hit_counts() {
            add_hits(&mut self.ended_hits, id, count);
        }
        self.outcomes.push_back((number, progress));
        if self.outcomes.len() > KNOWN_OUTCOME_LIMIT {
            self.outcomes.pop_front();
        }
        let name_program = |text: String| if self.group.has_several() && !text.contains(&ended.name) { format!("{}: {text}", ended.name) } else { text };
        let (status, output) = (name_program(status), name_program(output));
        StatusMessage::set(context, status);
        self.write(kind, output);
        if self.group.remove(number, &self.views()).is_some() {
            self.follow_choice(number, context);
        }
    }

    /// Returns `text` about the program of the start `number`, with the name of its project before it when the session has had several (DEBUGRUN-162).
    fn named(&self, number: u64, text: String) -> String {
        match self.run_of(number).filter(|_| self.group.has_several()) {
            Some(run) => format!("{}: {text}", run.name),
            None => text,
        }
    }

    /// Writes `text` about the program of the start `number` to the output "Debug" as [`Self::write`] does, with the name of its project before it when the
    /// session has had several (DEBUGRUN-162).
    fn write_about(&self, number: u64, kind: OutputLineKind, text: String) {
        self.write(kind, self.named(number, text));
    }

    /// Writes `text` to the output "Debug" in lines of its own, which have the kind `kind` (OUTCOLOR-003).
    fn write(&self, kind: OutputLineKind, text: String) {
        if let Some(output) = &self.output {
            output.append_as(kind, [OutputEntry { text, project_number: None, message: None }]);
        }
    }

    /// Writes `text`, which the program of the start `number` has written in `category`, to the output "Debug" as it comes: what it writes there next goes on
    /// in a line that has not ended (DEBUGRUN-006, DEBUGRUN-162). Its lines have no kind (OUTCOLOR-003).
    fn write_program_text(&mut self, number: u64, category: OutputCategory, text: &str) {
        let Some(output) = &self.output else { return };
        if self.last_written_in.replace((number, category)) != Some((number, category)) {
            output.end_written_line();
        }
        output.append_written(text);
    }

    /// Returns the state `debug.session` (DEBUGRUN-076) for whoever reads it now.
    fn state(&self, app: &App) -> Value {
        let mut state = Map::new();
        let Some(run) = self.shown_run() else {
            state.insert("state".to_owned(), json!(DebugPhase::Stopped.name()));
            state.extend(self.last_end.clone().map(|last_end| ("lastEnd".to_owned(), last_end)));
            return Value::Object(state);
        };
        let session = &run.session;
        state.insert("state".to_owned(), json!(phase_of(session).name()));
        state.insert("startNumber".to_owned(), json!(run.number));
        state.insert("project".to_owned(), json!(run.project.to_string_lossy()));
        state.insert("name".to_owned(), json!(run.name));
        state.insert("pauseCount".to_owned(), json!(self.group.pause_number(session.pause_count())));
        state.extend(session.process_id().map(|process_id| ("processId".to_owned(), json!(process_id))));
        state.extend(session.process_name().map(|process_name| ("processName".to_owned(), json!(process_name))));
        state.extend(session.is_standing_still().then(|| ("isStandingStill".to_owned(), json!(true))));
        if let DebugSessionState::Paused { reason, thread_id, text } = session.state() {
            state.insert("pauseReason".to_owned(), json!(pause_reason_name(*reason)));
            state.extend(thread_id.map(|paused_thread| ("pausedThread".to_owned(), json!(paused_thread.get()))));
            // It can hold what the program wrote, such as the message of an exception (DEBUGRUN-082).
            let pause_text = text.as_ref().map(|told| Guarded::new(told, Some(&READ_PROGRAM_OUTPUT)));
            state.extend(pause_text.map(|guarded| match AgentPermissions::read(app, &guarded) {
                Ok(told) => ("pauseText".to_owned(), json!(told)),
                Err(withheld) => ("withheld".to_owned(), json!(withheld)),
            }));
        }
        Value::Object(state)
    }

    /// Returns the state `debug.programs` (DEBUGRUN-164).
    fn programs_state(&self) -> Value {
        json!({ "programs": self.programs().iter().map(program_state).collect::<Vec<_>>() })
    }

    /// Returns the state `debug.threads` (DEBUGRUN-168) for whoever reads it now. The names are what the program holds (DEBUGRUN-082).
    fn threads_state(&self, app: &App) -> Value {
        let mut withheld = None;
        let threads: Vec<Value> = self
            .threads()
            .map(|thread| {
                let mut state = Map::new();
                state.insert("id".to_owned(), json!(thread.id.get()));
                match thread.name_for_reader(app) {
                    Ok(name) => state.extend((!name.is_empty()).then(|| ("name".to_owned(), json!(name)))),
                    Err(reason) => withheld = Some(reason),
                }
                state.insert("isCurrent".to_owned(), json!(thread.is_current));
                state.insert("isStopped".to_owned(), json!(thread.is_stopped));
                Value::Object(state)
            })
            .collect();
        let mut state = Map::new();
        state.insert("threads".to_owned(), json!(threads));
        state.extend(withheld.map(|reason| ("withheld".to_owned(), json!(reason))));
        Value::Object(state)
    }
}

impl fmt::Debug for DebugService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DebugService")
            .field("runs", &self.runs)
            .field("group", &self.group)
            .field("last_end", &self.last_end)
            .field("outcomes", &self.outcomes)
            .finish_non_exhaustive()
    }
}

impl DebugRun {
    /// Returns how the program stands, for what the programs of a session do together; `None` when it has ended.
    fn view(&self) -> Option<ProgramView> {
        let standing = match self.session.state() {
            _ if !self.session.has_begun() => ProgramStanding::Starting,
            DebugSessionState::Starting => ProgramStanding::Starting,
            DebugSessionState::Running => ProgramStanding::Running { can_be_paused: self.session.has_known_thread() },
            DebugSessionState::Paused { reason, .. } => {
                ProgramStanding::Paused { pause_count: self.session.pause_count(), reason: *reason, is_resuming: self.session.is_resuming() }
            }
            DebugSessionState::Ended(_) => return None,
        };
        Some(ProgramView { number: self.number, standing })
    }

    /// Takes note that the paused program was let run for `let_run_for`, until the debugger refuses that (DEBUGRUN-081).
    fn note_let_run(&mut self, let_run_for: CommandOrigin) {
        self.let_run_before = Some((self.let_run_for, self.session.pause_count()));
        self.let_run_for = let_run_for;
    }

    /// Lets it stand for whom the program was let run, when the debugger has done what it was asked for. When it has refused, the program is still in the
    /// pause that it was in, and it is again for whom it was before (DEBUGRUN-081). A debugger can say that the program runs before it refuses, so nothing is
    /// settled until the program has paused anew (DEBUGRUN-076).
    fn settle_who_let_it_run(&mut self) {
        let Some((before, pause_count)) = self.let_run_before else { return };
        let is_of_that_pause = self.session.pause_count() == pause_count;
        if self.session.is_resuming() || (is_of_that_pause && *self.session.state() == DebugSessionState::Running) {
            return;
        }
        self.let_run_before = None;
        if is_of_that_pause && matches!(self.session.state(), DebugSessionState::Paused { .. }) {
            self.let_run_for = before;
        }
    }

    /// Returns what is told now that the session has ended as `end` says.
    fn outcome(&self, end: &DebugSessionEnd) -> ToldEnd {
        let process_id = self.session.process_id();
        let program = match (self.session.process_name(), process_id) {
            (Some(process_name), Some(id)) => format!("The program '{process_name}' (process {id})"),
            (Some(process_name), None) => format!("The program '{process_name}'"),
            (None, _) => format!("The program of {}", self.name),
        };
        let has_ended = |exit_code| DebugProgress::Ended { process_id, exit_code };
        let (progress, kind, line) = match end {
            DebugSessionEnd::Exited { exit_code } => {
                let progress = has_ended(*exit_code);
                let exception = self.session.unhandled_exception();
                let status = exited_line(&program, *exit_code, exception.map(|_| "an unhandled exception"));
                let named = exception.and_then(|unhandled| unhandled.type_name.as_ref()).map(|type_name| format!("the unhandled exception {type_name}"));
                let output = named.map_or_else(|| status.clone(), |words| exited_line(&program, *exit_code, Some(&words)));
                return ToldEnd { progress, kind: OutputLineKind::BuildMessage, status, output };
            }
            DebugSessionEnd::Detached => {
                let line = format!("{program} is not debugged any more and runs on.");
                (DebugProgress::Detached { process_id }, OutputLineKind::BuildMessage, line)
            }
            DebugSessionEnd::Stopped if self.has_run && self.is_terminated => (has_ended(None), OutputLineKind::BuildMessage, format!("{program} was ended.")),
            DebugSessionEnd::Stopped if self.has_run => {
                (has_ended(None), OutputLineKind::BuildMessage, format!("{program} was ended, because debugging was stopped."))
            }
            DebugSessionEnd::Stopped => {
                let cause = "debugging was stopped before the program ran".to_owned();
                let line = format!("Debugging of {} was stopped before the program ran.", self.name);
                (DebugProgress::NotStarted { cause }, OutputLineKind::BuildMessage, line)
            }
            DebugSessionEnd::DebuggerFailed { reason } => {
                let progress = if self.has_run { has_ended(None) } else { DebugProgress::NotStarted { cause: as_clause(reason) } };
                (progress, OutputLineKind::Error, format!("Debugging of {} has ended. {}", self.name, as_sentence(reason)))
            }
            DebugSessionEnd::DebuggerNotStarted { reason } => {
                let line = format!("{} is not debugged. {}", self.name, as_sentence(reason));
                (DebugProgress::NotStarted { cause: as_clause(reason) }, OutputLineKind::Error, line)
            }
        };
        ToldEnd { progress, kind, status: line.clone(), output: line }
    }
}

/// Returns how much processor time the operating system says that the process `process_id` has used; `None` when it does not say or the process has ended.
fn processor_time_of(process_id: u32) -> Option<Duration> {
    let usage = ProcessMeter::open(process_id).and_then(|meter| meter.read()).ok().flatten()?;
    Some(usage.processor_time)
}

/// Returns `place` as the session is told it: by the line of the program that is debugged.
fn destination_of(place: &RunPlace, app: &App) -> RunDestination {
    let (source, line) = BreakpointService::place_in_program(app, &place.path, place.start);
    RunDestination { source, line, is_forced: place.is_forced }
}

/// What is told of the end of a session.
struct ToldEnd {
    /// How far the start has come.
    progress: DebugProgress,
    /// The kind of the line in the output "Debug".
    kind: OutputLineKind,
    /// What the status bar says. Agents read it without a permission, so it names no exception (DEBUGRUN-082).
    status: String,
    /// The line in the output "Debug".
    output: String,
}

/// Returns the line that says that `program` ended by itself with `exit_code`, if one is known, and by `exception`, which are the words for the unhandled
/// exception that ended it, if one did (DEBUGRUN-063).
fn exited_line(program: &str, exit_code: Option<i64>, exception: Option<&str>) -> String {
    match (exit_code, exception) {
        (None, None) => format!("{program} has ended."),
        (Some(code), None) => format!("{program} has ended with exit code {code}."),
        (None, Some(words)) => format!("{program} was ended by {words}."),
        (Some(code), Some(words)) => format!("{program} has ended with exit code {code}, by {words}."),
    }
}

/// Returns what the state tells as `lastEnd` of the session of the start `number`, which ended as `end` says (DEBUGRUN-076); `None` when the debugger
/// was not started, so that there was no session.
fn last_end_state(number: u64, end: &DebugSessionEnd) -> Option<Value> {
    let mut last_end = Map::new();
    last_end.insert("startNumber".to_owned(), json!(number));
    let how = match end {
        DebugSessionEnd::Exited { exit_code } => {
            last_end.extend(exit_code.map(|code| ("exitCode".to_owned(), json!(code))));
            "exited"
        }
        DebugSessionEnd::Stopped => "stopped",
        DebugSessionEnd::Detached => "detached",
        DebugSessionEnd::DebuggerFailed { reason } => {
            last_end.insert("reason".to_owned(), json!(as_sentence(reason)));
            "debuggerFailed"
        }
        DebugSessionEnd::DebuggerNotStarted { .. } => return None,
    };
    last_end.insert("how".to_owned(), json!(how));
    Some(Value::Object(last_end))
}

/// Adds `count` hits of the breakpoint `id` to `hits`.
fn add_hits(hits: &mut HashMap<BreakpointId, u64>, id: BreakpointId, count: u64) {
    let all = hits.entry(id).or_default();
    *all = all.saturating_add(count);
}

/// Returns `program` as the state `debug.programs` tells it (DEBUGRUN-164).
fn program_state(program: &DebuggedProgram) -> Value {
    let mut state = Map::new();
    state.insert("startNumber".to_owned(), json!(program.start_number));
    state.insert("name".to_owned(), json!(program.name));
    state.insert("project".to_owned(), json!(program.project.to_string_lossy()));
    state.insert("path".to_owned(), json!(program.path));
    state.insert("state".to_owned(), json!(program.phase.name()));
    state.insert("isCurrent".to_owned(), json!(program.is_current));
    state.extend(program.process_id.map(|process_id| ("processId".to_owned(), json!(process_id))));
    state.extend(program.process_name.as_ref().map(|process_name| ("processName".to_owned(), json!(process_name))));
    state.extend(program.pause_reason.map(|reason| ("pauseReason".to_owned(), json!(pause_reason_name(reason)))));
    state.extend(program.has_unseen_stop.then(|| ("hasUnseenStop".to_owned(), json!(true))));
    Value::Object(state)
}

/// Returns how far `session` is; one that has ended counts as stopped.
const fn phase_of(session: &DebugSession) -> DebugPhase {
    match session.state() {
        DebugSessionState::Starting => DebugPhase::Starting,
        DebugSessionState::Running => DebugPhase::Running,
        DebugSessionState::Paused { .. } => DebugPhase::Paused,
        DebugSessionState::Ended(_) => DebugPhase::Stopped,
    }
}

/// Returns `reason` as a sentence: it begins with a capital letter and ends with a full stop.
fn as_sentence(reason: &str) -> String {
    let mut characters = reason.trim().chars();
    let mut sentence: String = characters.next().into_iter().flat_map(char::to_uppercase).chain(characters).collect();
    if !sentence.ends_with(['.', '!', '?']) {
        sentence.push('.');
    }
    sentence
}

/// Returns `reason` as words that can follow "because": they begin with a small letter and end without a full stop.
fn as_clause(reason: &str) -> String {
    let mut characters = reason.trim().trim_end_matches('.').chars();
    characters.next().into_iter().flat_map(char::to_lowercase).chain(characters).collect()
}

/// Returns what the state `debug.session` calls `reason` (DEBUGRUN-076).
const fn pause_reason_name(reason: PauseReason) -> &'static str {
    match reason {
        PauseReason::Step => "step",
        PauseReason::Breakpoint => "breakpoint",
        PauseReason::Exception => "exception",
        PauseReason::Requested => "break",
        PauseReason::Entry => "entry",
        PauseReason::Unknown => "unknown",
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_service.rs"]
mod tests;
