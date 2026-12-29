//! The [`DebugService`] type.

use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription, Task};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_debug_adapter::{
    ANSWER_TIME_LIMIT, CallFrame, CallFrameId, DebugAdapterClient, DebugAdapterEvent, ExceptionBreaks, OutputCategory, PauseReason, SourceFile,
    ThrownException, VariableSetId, has_symbols,
};
use rustide_host_protocol::EvaluationStep;
use rustide_platform::{PathDestination, ProcessMeter, can_be_local_file};
use rustide_workspace::{
    BreakpointBinding, BreakpointPart, DebugAnswer, DebugSession, DebugSessionEnd, DebugSessionError, DebugSessionEvent, DebugSessionState, DebugSessionStep,
    DebugStepKind, ExpressionAnswer, FinishedPlan, HELD_OUTPUT_PATIENCE, LateEnvironment, LineBreakpoint, OutputEntry, OutputLimits, OutputLineKind,
    OutputText, PausedFrames, RunDestination, STANDSTILL_LOOK_INTERVAL, in_one_line,
};
use serde_json::{Map, Value, json};

use crate::{
    AgentPermissions, BreakpointService, ChosenFrame, CommandDispatcher, DebugPhase, DebugProgress, DebugServiceError, DebugStart, DebuggedExpression,
    DebuggedModule, DebuggedProgramEvent, DebuggedVariables, ExitFinisher, ExitWork, FileAccess, MarkNote, OutputService, PausedCall, READ_PROGRAM_OUTPUT,
    RunPlace, StateRegistry, StatusMessage, frame_destinations::FrameDestinations, refresh_main_window_overlays, register_exit_work, told_program::ToldProgram,
};

/// The name of the output that gets what the debugged program writes and what the debugger reports (DEBUGRUN-025).
const DEBUG_OUTPUT: &str = "Debug";

/// The longest time that an exiting Rustide gives the service. Ending the debugger takes none of it: the processes are ended by force, and a Rustide
/// that exits does not wait until they are gone (DEBUGRUN-029).
const ENDING_PATIENCE: Duration = Duration::from_secs(1);

/// Tells how much processor time the process with a number has used, or `None` when that is not known. It is asked away from the user interface thread.
pub type ProcessorClock = Arc<dyn Fn(u32) -> Option<Duration> + Send + Sync>;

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
    /// Where the debugged program or its debugger wrote last. Only what the same one writes next goes on in a line that has not ended (DEBUGRUN-006).
    last_written_in: Option<OutputCategory>,
    /// The session, or the debugger that is being started for one.
    run: Option<DebugRun>,
    /// The exceptions that programs pause at, once a feature has told them (DEBUGRUN-065).
    exception_breaks: Option<ExceptionBreaks>,
    /// What the state tells of how the last session ended.
    last_end: Option<Value>,
    /// The start whose session or debugger ended last, with how far it had come.
    last_outcome: Option<(u64, DebugProgress)>,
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
                run: None,
                exception_breaks: None,
                last_end: None,
                last_outcome: None,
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
        app.try_global::<MainDebug>().is_some_and(|main| main.0.read(app).run.is_some())
    }

    /// Returns whether [`Self::check_frame_file`] lets the one with `access` be told of a frame in the file at `path`. Without a session an agent is told of
    /// none.
    pub(crate) fn may_be_told_of_frame(app: &App, path: &Path, access: &FileAccess) -> bool {
        let service = app.try_global::<MainDebug>().map(|main| main.0.read(app));
        service.map_or_else(|| access.is_unrestricted(), |debug| debug.check_frame_file(path, access).is_ok())
    }

    /// Returns the name of the project whose program is being debugged, for what has to name it; `None` while there is no session, which includes the
    /// time in which its debugger is being started (DEBUGRUN-028).
    pub(crate) fn debugged_program(app: &App) -> Option<String> {
        app.try_global::<MainDebug>().and_then(|main| main.0.read(app).shown_run()).map(|run| run.name.clone())
    }

    /// Returns the number of the pause that the program is in, counted from one within the session, with what the debugger has told of the calls of
    /// the paused thread so far, the newest first; `None` while the program is not paused. The observers of the service are told when the debugger
    /// has listed the calls, so a feature that shows where the program is needs to ask the debugger nothing (DEBUGRUN-044, DEBUGRUN-050).
    pub fn paused_frames(&self) -> Option<(u64, &PausedFrames)> {
        let session = self.session()?;
        matches!(session.state(), DebugSessionState::Paused { .. }).then(|| (session.pause_count(), session.frames()))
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
        let Some((pause, PausedFrames::Listed { frames, .. })) = self.paused_frames() else { return Err(DebugServiceError::NoSuchFrame) };
        if frames.get(index).ok_or(DebugServiceError::NoSuchFrame)?.source.is_none() {
            return Err(DebugServiceError::FrameWithoutSource);
        }
        if let Some(run) = &mut self.run {
            run.chosen_frame = Some((pause, index));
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
        self.run.as_ref().and_then(|run| run.destinations.of(run.session.pause_count(), path))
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
        if let Some(run) = &mut self.run {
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
        let has_given_up = self.run.as_mut().is_some_and(|run| run.session.cancel_expression());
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
        if let Some(run) = &mut self.run {
            let (start, step) = (run.number, run.session.withdraw_plan(number));
            self.apply(start, step, context);
        }
    }

    /// Returns the number of the start whose session there is; `None` without one.
    pub(crate) fn session_number(&self) -> Option<u64> {
        self.run.as_ref().map(|run| run.number)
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
    /// paused at one, and until the debugger has answered (DEBUGRUN-060, DEBUGRUN-125). It is what the program holds, so whoever tells an agent of it asks for
    /// the permission [`READ_PROGRAM_OUTPUT`].
    pub fn thrown_exception(&self) -> Option<Result<&ThrownException, &str>> {
        let session = self.session()?;
        session.exception().map(Ok).or_else(|| session.untold_exception().map(Err))
    }

    /// Returns what the debugger said of the pause that the program is in, if anything. It can hold the message of an exception, so an agent needs the
    /// permission [`READ_PROGRAM_OUTPUT`] for it (DEBUGRUN-082).
    pub fn pause_text(&self) -> Option<&str> {
        if let DebugSessionState::Paused { text, .. } = self.session()?.state() { text.as_deref() } else { None }
    }

    /// Returns the note that a feature gave to the pause that the program is in (DEBUGRUN-060).
    pub fn pause_note(&self) -> Option<&MarkNote> {
        let (pause, _) = self.paused_frames()?;
        self.run.as_ref()?.pause_note.as_ref().filter(|(given_in, _)| *given_in == pause).map(|(_, note)| note)
    }

    /// Gives the pause that the program is in the note `note`, in place of the one before, or takes that away, and tells the observers when it is another one.
    /// Nothing happens while the program is not paused.
    pub fn set_pause_note(&mut self, note: Option<MarkNote>, context: &mut Context<'_, Self>) {
        let Some((pause, _)) = self.paused_frames() else { return };
        if self.pause_note() == note.as_ref() {
            return;
        }
        if let Some(run) = &mut self.run {
            run.pause_note = note.map(|given| (pause, given));
            context.notify();
        }
    }

    /// Returns on whose behalf a feature opens the file in which the program has paused (DEBUGRUN-081): in a session that was begun for an agent, the one for
    /// whom the program was let run last, and in every other session the one it was begun for, whoever stepped since. Without a session it is Rustide.
    pub fn pauses_for(&self) -> CommandOrigin {
        self.run.as_ref().map_or(CommandOrigin::Rustide, |run| match run.begun_for {
            CommandOrigin::Agent(_) => run.let_run_for,
            CommandOrigin::User | CommandOrigin::Rustide => run.begun_for,
        })
    }

    /// Returns how far the session of the start `number` has come; `None` when that start has no session and is not the one whose session ended last.
    pub fn progress_of(&self, number: u64) -> Option<DebugProgress> {
        if let Some(run) = self.run.as_ref().filter(|run| run.number == number) {
            return Some(match run.session.state() {
                // A debugger that was not given the program yet knows nothing of it, whatever it says.
                _ if !run.session.has_begun() => DebugProgress::Starting,
                DebugSessionState::Starting => DebugProgress::Starting,
                DebugSessionState::Running | DebugSessionState::Paused { .. } | DebugSessionState::Ended(_) => {
                    DebugProgress::Running { process_id: run.session.process_id() }
                }
            });
        }
        self.last_outcome.as_ref().filter(|(ended, _)| *ended == number).map(|(_, progress)| progress.clone())
    }

    /// Begins the session of `start`: chooses the output "Debug", which the first session brings, starts the debugger and hands it the program
    /// (DEBUGRUN-020, DEBUGRUN-025). The state shows the session once the debugger has taken up the conversation.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::SessionExists`] when there is a session, and [`DebugServiceError::DebuggerStarting`] when the debugger of one is
    /// being started. No debugger is started then.
    pub fn begin(&mut self, start: DebugStart, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if let Some(run) = &self.run {
            let state = run.session.state().name();
            return Err(if run.session.has_begun() { DebugServiceError::SessionExists { state } } else { DebugServiceError::DebuggerStarting });
        }
        if self.output.is_none() {
            self.output = Some(OutputService::register_sensitive(context, DEBUG_OUTPUT, &READ_PROGRAM_OUTPUT).unwrap_or_else(|name| {
                tracing::error!("another feature has taken the output {name}, so what the debugger reports is shown nowhere");
                OutputText::new(OutputLimits::default())
            }));
        }
        OutputService::choose(context, DEBUG_OUTPUT);
        let DebugStart { number, project, name, launch, connect } = start;
        let module_name = launch.module_name();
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
        self.run = Some(DebugRun {
            _following: following,
            held_output: Vec::new(),
            standstill_look: None,
            number,
            project,
            name,
            module_name,
            session,
            told: ToldProgram::default(),
            has_run: false,
            begun_for,
            let_run_for: begun_for,
            let_run_before: None,
            chosen_frame: None,
            destinations: FrameDestinations::default(),
            pause_note: None,
        });
        self.last_outcome = None;
        for (source, breakpoints) in BreakpointService::begin_session(context) {
            self.set_breakpoints(source, breakpoints, context);
        }
        self.apply(number, step, context);
        if let Some(telling) = set {
            self.apply(number, telling, context);
        }
        Self::tell(context);
        Ok(())
    }

    /// Begins the session of `start` as [`Self::begin`] does, whose program runs to `place` from its start (DEBUGRUN-120).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::begin`] returns in the same cases.
    pub fn begin_to(&mut self, start: DebugStart, place: &RunPlace, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let number = start.number;
        self.begin(start, context)?;
        let destination = destination_of(place, context);
        if let Some(run) = &mut self.run {
            let step = run.session.set_destination(destination);
            self.apply(number, step, context);
        }
        Ok(())
    }

    /// Gives the program, whose session was begun a moment ago, the variables too that are in `environment` once its debugger was started. Nothing happens when
    /// no debugger is being started.
    pub fn set_late_environment(&mut self, environment: LateEnvironment) {
        if let Some(run) = &mut self.run {
            run.session.set_late_environment(environment);
        }
    }

    /// Makes the program of the session, and of every later one, pause at the exceptions of `breaks` in place of those told before (DEBUGRUN-065). The
    /// debugger of a session is told at once. What it refuses is told in the status bar.
    pub fn set_exception_breaks(&mut self, breaks: ExceptionBreaks, context: &mut Context<'_, Self>) {
        if self.exception_breaks.as_ref() == Some(&breaks) {
            return;
        }
        self.exception_breaks = Some(breaks.clone());
        if let Some(run) = &mut self.run {
            let number = run.number;
            let step = run.session.set_exception_breaks(breaks);
            self.apply(number, step, context);
        }
    }

    /// Asks the debugger to let the paused program run on (DEBUGRUN-075).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::resume`] returns when the session cannot do it.
    pub fn resume(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.let_run(None, DebugSession::resume, context)
    }

    /// Asks the debugger to let the paused program run on until it comes to `place`, which is forgotten as soon as the program pauses anywhere
    /// (DEBUGRUN-120). It pauses there as after a step. The place is no breakpoint, and nothing lists it.
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::run_to`] returns when the session cannot do it.
    pub fn run_to(&mut self, place: &RunPlace, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        let destination = destination_of(place, context);
        self.let_run(None, |session| session.run_to(destination), context)
    }

    /// Asks the debugger to pause the running program (DEBUGRUN-024).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::pause`] returns when the session cannot do it.
    pub fn pause(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.command(DebugSession::pause, context)
    }

    /// Asks the debugger to let the paused program take a step of `kind` (DEBUGRUN-030).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] without a session, and what [`DebugSession::step`] returns when the session cannot do it.
    pub fn step(&mut self, kind: DebugStepKind, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        self.let_run(Some(kind), |session| session.step(kind), context)
    }

    /// Sets the breakpoints of `source` that are on to `breakpoints`, in place of the file's earlier ones. Nothing happens when no debugger is there.
    pub(crate) fn set_breakpoints(&mut self, source: SourceFile, breakpoints: Vec<LineBreakpoint>, context: &mut Context<'_, Self>) {
        let Some(run) = self.run.as_mut() else { return };
        let number = run.number;
        let step = run.session.set_breakpoints(source, breakpoints);
        self.apply(number, step, context);
    }

    /// Returns what the debugger says of the breakpoint that was set on `line` of the file at `path`; `None` when there is no debugger or none was set there.
    pub(crate) fn breakpoint_binding(app: &App, path: &Path, line: u32) -> Option<BreakpointBinding> {
        let run = app.try_global::<MainDebug>()?.0.read(app).run.as_ref()?;
        run.session.breakpoint_on(&path.to_string_lossy(), line).map(|breakpoint| breakpoint.binding.clone())
    }

    /// Returns the session that has the breakpoints, also while its debugger is being started, for what it knows of them.
    pub(crate) fn session_with_breakpoints(&self) -> Option<&DebugSession> {
        self.run.as_ref().map(|run| &run.session)
    }

    /// Ends the session, the debugger and the program at once and without a question (DEBUGRUN-022), or gives up the start whose debugger is still being
    /// started (DEBUGRUN-085).
    ///
    /// # Errors
    ///
    /// Returns [`DebugServiceError::NoSession`] when there is no session and no debugger is being started.
    pub fn stop(&mut self, context: &mut Context<'_, Self>) -> Result<(), DebugServiceError> {
        if self.run.is_none() {
            return Err(DebugServiceError::NoSession);
        }
        self.end_everything(context);
        Ok(())
    }

    /// Ends the session and the debugger at once, also a debugger that is still being started: nothing of them stays behind (DEBUGRUN-026).
    pub fn end_everything(&mut self, context: &mut Context<'_, Self>) {
        let Some(run) = self.run.as_mut() else { return };
        let number = run.number;
        let step = run.session.stop();
        self.apply(number, step, context);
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

    /// Registers the state `debug.session` (DEBUGRUN-076).
    ///
    /// # Errors
    ///
    /// Returns the identifier when the state is already registered.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let service = Self::global(app);
        StateRegistry::register(
            app,
            "debug.session",
            "The debugging session: its state (stopped, starting, running or paused). While there is a session: the number of its start in debug.starts, the path and the name of the project, how often the program has paused, and the program's process once the debugger told it. While running: isStandingStill, which is there and true only when the debugger says that the program runs but holds it still for good, so that only restarting or stopping helps. While paused: the reason (step, breakpoint, exception, break or entry), the thread, and what the debugger says about the pause, which can be the message of an exception: while it is kept from AI agents, withheld says so instead and names the permission that the user can switch on. Without a session: how the last one ended (exited, with the exit code unless an unhandled exception ended the program and the debugger did not tell its code, stopped, or debuggerFailed with the reason).",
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
            DebugSessionState::Paused { .. } => Ok((run.number, run.session.pause_count())),
            state @ (DebugSessionState::Starting | DebugSessionState::Running | DebugSessionState::Ended(_)) => {
                Err(DebugSessionError::NotPaused { state: state.clone() }.into())
            }
        }
    }

    /// Returns the debugger and the program of the session; `None` while there is no session.
    fn shown_run(&self) -> Option<&DebugRun> {
        self.run.as_ref().filter(|run| run.session.has_begun())
    }

    /// Returns the current call of the paused thread and its place among the calls.
    fn placed_current_frame(&self) -> Option<(usize, &CallFrame)> {
        let (pause, PausedFrames::Listed { frames, .. }) = self.paused_frames()? else { return None };
        let chosen = self.run.as_ref().and_then(|run| run.chosen_frame).filter(|(chosen_in, _)| *chosen_in == pause);
        let index = chosen.map_or(0, |(_, index)| index);
        frames.get(index).map(|frame| (index, frame))
    }

    /// Tells the observers and the main window that the session changed.
    fn tell(context: &mut Context<'_, Self>) {
        refresh_main_window_overlays(context);
        context.notify();
    }

    /// Runs `command`, which lets the paused program run or take `step`, on the session, and keeps for whom, until the debugger refuses it (DEBUGRUN-081).
    fn let_run(
        &mut self,
        step: Option<DebugStepKind>,
        command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DebugServiceError> {
        self.command(command, context)?;
        if let Some(run) = &mut self.run {
            run.let_run_before = Some((run.let_run_for, run.session.pause_count()));
            run.let_run_for = CommandDispatcher::origin(context);
            run.told.ask(step);
        }
        Ok(())
    }

    /// Runs `command` on the session.
    fn command(
        &mut self,
        command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DebugServiceError> {
        let run = self.run.as_mut().filter(|run| run.session.has_begun()).ok_or(DebugServiceError::NoSession)?;
        let number = run.number;
        let step = command(&mut run.session)?;
        self.apply(number, step, context);
        Ok(())
    }

    /// Takes `event`, which the debugger of the start `number` reported.
    fn take_event(&mut self, number: u64, event: DebugAdapterEvent, context: &mut Context<'_, Self>) {
        let Some(run) = self.run.as_mut().filter(|run| run.number == number) else { return };
        let step = run.session.handle_event(event);
        self.apply(number, step, context);
    }

    /// Takes `answer`, which the debugger of the start `number` gave.
    fn take_answer(&mut self, number: u64, answer: DebugAnswer, context: &mut Context<'_, Self>) {
        let Some(run) = self.run.as_mut().filter(|run| run.number == number) else { return };
        let step = run.session.handle_answer(answer);
        self.apply(number, step, context);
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
        if let Some(run) = &mut self.run {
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
            has_changed |= self.take_session_event(event, context);
        }
        if has_changed {
            self.follow_state(context);
            self.follow_frame_files(context);
            Self::tell(context);
        }
    }

    /// Finds out in the background where the paths of the frames lead, once for each pause (DEBUGRUN-117). A path is a word of another program, so nothing is
    /// asked about one that is not that of an ordinary file on this computer (DEBUGRUN-081).
    fn follow_frame_files(&mut self, context: &Context<'_, Self>) {
        let Some((pause, PausedFrames::Listed { frames, .. })) = self.paused_frames() else { return };
        if self.run.as_ref().is_some_and(|run| run.destinations.is_of(pause)) {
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
                if let Some(run) = &mut this.run {
                    run.destinations.take(pause, found);
                    update_context.notify();
                }
            });
            if taking.is_err() {
                tracing::debug!("the paths of the frames were followed after Rustide had let go of the debugging session");
            }
        });
        if let Some(run) = &mut self.run {
            run.destinations = FrameDestinations::following(pause, following);
        }
    }

    /// Shows the text that the program of the start `number` has written in `category` without a line end, unless more follows in time. A wait that began with
    /// an earlier piece of the text ends (DEBUGRUN-006).
    fn wait_for_rest_of_line(&mut self, number: u64, category: OutputCategory, context: &Context<'_, Self>) {
        let Some(run) = self.run.as_mut().filter(|run| run.number == number) else { return };
        let waiting = context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(HELD_OUTPUT_PATIENCE).await;
            let showing = service.update(task_context, |this, update_context| {
                let Some(waited_for) = this.run.as_mut().filter(|current| current.number == number) else { return };
                let step = waited_for.session.show_held_output(category);
                this.apply(number, step, update_context);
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
        let Some(run) = self.run.as_mut().filter(|run| run.number == number) else { return };
        run.standstill_look = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(STANDSTILL_LOOK_INTERVAL).await;
            let reading = service.update(task_context, |this, update_context| {
                let clock = Arc::clone(&this.processor_clock);
                let process_id = this.session().and_then(DebugSession::process_id);
                update_context.background_spawn(async move { process_id.and_then(|id| clock(id)) })
            });
            let Ok(reading) = reading else { return };
            let processor_time = reading.await;
            let looking = service.update(task_context, |this, update_context| {
                let Some(looked_at) = this.run.as_mut().filter(|current| current.number == number) else { return };
                let step = looked_at.session.look_for_standstill(processor_time);
                this.apply(number, step, update_context);
            });
            if looking.is_err() {
                tracing::debug!("a program was to be looked at after Rustide had let go of the debugging session");
            }
        }));
    }

    /// Tells the user that the program stands still because of the debugger and what helps, or that it runs after all (DEBUGRUN-130).
    fn tell_standstill(&self, context: &mut Context<'_, Self>) {
        let Some(run) = &self.run else { return };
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

    /// Takes `event` of the session: writes to the output what it reports, and returns whether what the service tells its observers may have changed.
    fn take_session_event(&mut self, event: DebugSessionEvent, context: &mut Context<'_, Self>) -> bool {
        match event {
            // The frames of a pause and what the debugger says of breakpoints are part of what the service tells its observers (DEBUGRUN-044, BREAKPOINT-013).
            DebugSessionEvent::StateChanged => {
                self.tell_program(context);
                return true;
            }
            DebugSessionEvent::FramesChanged | DebugSessionEvent::BreakpointsChanged => return true,
            DebugSessionEvent::Output { category, text } => {
                self.write_program_text(category, &text);
                context.emit(DebuggedProgramEvent::Wrote { category, text });
            }
            DebugSessionEvent::ModuleLoaded { path, symbol_status, .. } => {
                self.tell_module(&path, symbol_status.as_deref(), context);
                let status = symbol_status.map_or_else(String::new, |status| format!(" {}", in_one_line(&status)));
                self.write(OutputLineKind::BuildMessage, format!("Loaded {}.{status}", in_one_line(&path)));
            }
            DebugSessionEvent::ThreadEnded { thread_id } => self.write(OutputLineKind::BuildMessage, format!("Thread {thread_id} has ended.")),
            DebugSessionEvent::MessageLeftOut { length } => {
                self.write(OutputLineKind::Warning, format!("A message of the debugger was too long ({length} bytes) and was left out."));
            }
            DebugSessionEvent::DeepMessageLeftOut => {
                self.write(OutputLineKind::Warning, "A message of the debugger was nested too deeply and was left out.".to_owned());
            }
            DebugSessionEvent::ExceptionChanged => {
                self.write_exception();
                return true;
            }
            DebugSessionEvent::StandstillChanged => {
                self.tell_standstill(context);
                return true;
            }
            DebugSessionEvent::CommandRefused { reason } => StatusMessage::set(context, reason),
            DebugSessionEvent::BreakpointMessage { text } => self.write(OutputLineKind::BuildText, text),
            DebugSessionEvent::BreakpointFailed { part, reason } => {
                let failed = match part {
                    BreakpointPart::Condition => "The condition of a breakpoint could not be evaluated",
                    BreakpointPart::Message => "The message of a breakpoint could not be evaluated",
                };
                // Agents read the status bar without a permission, and the reason can repeat the expression and what the program holds (BREAKPOINT-083).
                StatusMessage::set(context, format!("{failed}, so the program is paused there. The output \"{DEBUG_OUTPUT}\" tells why."));
                self.write(OutputLineKind::Warning, format!("{failed}: {reason}"));
            }
            DebugSessionEvent::ScopesListed { frame_id, scopes } => context.emit(DebuggedVariables::Scopes { frame_id, scopes }),
            DebugSessionEvent::VariablesListed { set, first, variables } => context.emit(DebuggedVariables::Members { set, first, variables }),
            DebugSessionEvent::VariablesCancelled => context.emit(DebuggedVariables::Cancelled),
            DebugSessionEvent::ExpressionEvaluated { number, answer } => {
                let is_still_paused = !matches!(answer, ExpressionAnswer::RanOn | ExpressionAnswer::SessionEnded);
                context.emit(DebuggedExpression { number, answer });
                if is_still_paused {
                    context.emit(DebuggedVariables::Outdated);
                }
            }
        }
        false
    }

    /// Tells the subscribers what is new about the program and its session.
    fn tell_program(&mut self, context: &mut Context<'_, Self>) {
        let news = self.run.as_mut().map(|run| run.told.news(&run.session));
        for event in news.into_iter().flatten() {
            context.emit(event);
        }
    }

    /// Tells the subscribers that the module at `path` was loaded, of whose symbols the debugger says `symbol_status`.
    fn tell_module(&self, path: &str, symbol_status: Option<&str>, context: &mut Context<'_, Self>) {
        let Some(run) = &self.run else { return };
        let file_name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        context.emit(DebuggedModule {
            path: PathBuf::from(path),
            has_symbols: symbol_status.and_then(has_symbols),
            is_program: run.module_name.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(file_name)),
            project_name: run.name.clone(),
        });
    }

    /// Writes the exception that the program paused at, once the debugger has told of it, or why it did not (DEBUGRUN-025, DEBUGRUN-125).
    fn write_exception(&self) {
        let details = match self.thrown_exception() {
            Some(Ok(thrown)) => &thrown.details,
            Some(Err(reason)) => {
                self.write(OutputLineKind::Warning, reason.to_owned());
                return;
            }
            None => return,
        };
        let (type_name, source) = (in_one_line(&details.full_type_name), in_one_line(&details.source));
        let line = match &details.message {
            Some(message) => format!("Exception {type_name} in {source}: {message}"),
            None => format!("Exception {type_name} in {source}."),
        };
        self.write(OutputLineKind::BuildMessage, line);
    }

    /// Takes note that the program has run, or that the session has ended: then it says so in the output and in the status bar, keeps how the session
    /// ended, and lets go of it.
    fn follow_state(&mut self, context: &mut Context<'_, Self>) {
        let Some(run) = self.run.as_mut() else { return };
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
        let Some(ended) = self.run.take() else { return };
        let ToldEnd { progress, kind, status, output } = ended.outcome(&end);
        if let Some(last_end) = ended.session.has_begun().then(|| last_end_state(ended.number, &end)).flatten() {
            self.last_end = Some(last_end);
        }
        self.last_outcome = Some((ended.number, progress));
        StatusMessage::set(context, status);
        self.write(kind, output);
    }

    /// Writes `text` to the output "Debug" in lines of its own, which have the kind `kind` (OUTCOLOR-003).
    fn write(&self, kind: OutputLineKind, text: String) {
        if let Some(output) = &self.output {
            output.append_as(kind, [OutputEntry { text, project_number: None, message: None }]);
        }
    }

    /// Writes `text`, which was written in `category`, to the output "Debug" as it comes: what is written there next goes on in a line that has not ended
    /// (DEBUGRUN-006). Its lines have no kind (OUTCOLOR-003).
    fn write_program_text(&mut self, category: OutputCategory, text: &str) {
        let Some(output) = &self.output else { return };
        if self.last_written_in.replace(category) != Some(category) {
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
        state.insert("pauseCount".to_owned(), json!(session.pause_count()));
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
}

impl fmt::Debug for DebugService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DebugService")
            .field("run", &self.run)
            .field("last_end", &self.last_end)
            .field("last_outcome", &self.last_outcome)
            .finish_non_exhaustive()
    }
}

impl DebugRun {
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
        DebugSessionEnd::DebuggerFailed { reason } => {
            last_end.insert("reason".to_owned(), json!(as_sentence(reason)));
            "debuggerFailed"
        }
        DebugSessionEnd::DebuggerNotStarted { .. } => return None,
    };
    last_end.insert("how".to_owned(), json!(how));
    Some(Value::Object(last_end))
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
