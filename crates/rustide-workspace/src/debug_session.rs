//! The [`DebugSession`] type.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt, mem,
    ops::ControlFlow,
    time::{Duration, Instant},
};

use async_channel::Receiver;
use rustide_debug_adapter::{
    AdapterBreakpointId, AdapterRequest, AdapterResponse, BreakpointStatus, CallFrame, CallFrameId, DebugAdapterClient, DebugAdapterError, DebugAdapterEvent,
    DebuggedThread, DebuggedThreadId, ExceptionBreaks, LaunchRequest, LeftOutEvent, OutputCategory, PauseReason, SourceFile, ThrownException, VariableScope,
    VariableSetId,
};
use rustide_host_protocol::EvaluationStep;

use crate::{
    BreakpointBinding, BreakpointId, BreakpointSettings, DebugSessionEnd, DebugSessionError, DebugSessionEvent, DebugSessionState, DebugSessionStep,
    DebugStepKind, FinishedPlan, LateEnvironment, LineBreakpoint, PausedFrames, PendingDebugAnswer, PlanAnswer, RunDestination, SessionBreakpoint,
    UnhandledException,
    breakpoint_decision::{BreakpointDecision, DecisionNeed, ProgressByBreakpoint, StopPlace},
    debugger_words::in_one_line,
    evaluation_queue::{EvaluationEnd, EvaluationQueue},
    file_breakpoints::{FileBreakpoints, binding_of},
    held_run::{HeldRun, RunWish},
    left_pause::LeftPause,
    open_decision::{DebuggerStop, DecisionStage, OpenDecision},
    open_expression::is_of_the_request_alone,
    pause_watch::PauseWatch,
    pending_debug_answer::{AnswerPurpose, DebugAnswer},
    replaced_calls::{CallSearch, ReplacedCalls},
    standstill_watch::StandstillWatch,
    step_goal::{StepCourse, StepGoal},
    unfinished_output::UnfinishedOutput,
};

/// How many of the newest frames of the thread that paused a session asks the debugger for, and the most that it keeps of what the debugger lists
/// (DEBUGRUN-056).
pub const LISTED_FRAME_LIMIT: u32 = 1_000;

/// The most threads of the paused program that a session keeps of what the debugger lists (DEBUGRUN-168).
pub const LISTED_THREAD_LIMIT: usize = 1_000;

/// The most characters of the path of a frame's source. One that has more counts as not known (DEBUGRUN-110).
const LONGEST_SOURCE_PATH: usize = 4_096;

/// How many modules of the program a session knows by name at most. Programs have a few hundred; the limit bounds what a debugger can make a session keep.
pub const KNOWN_MODULE_LIMIT: usize = 10_000;

/// How long text without a line end is held back for the rest of its line before it is shown as it is (DEBUGRUN-006).
pub const HELD_OUTPUT_PATIENCE: Duration = Duration::from_millis(100);

/// How long after the program was let run, and after each answer, somebody looks whether it stands still because of the debugger (DEBUGRUN-130).
pub const STANDSTILL_LOOK_INTERVAL: Duration = Duration::from_millis(200);

/// One debugging session: a program under the debugger, from the moment it is handed to the debugger until the session has ended (DEBUGRUN-001).
///
/// The session never waits, so it can live on the user interface thread. Whoever owns it brings it what happens: each event of [`Self::adapter_events`]
/// through [`Self::handle_event`], and the answer to each request the session sent, which a [`DebugSessionStep`] hands out as a pending answer, through
/// [`Self::handle_answer`]. An answer and an event may come in either order; the events come in the order the debugger sent them. Text that the program writes
/// without a line end is held: whoever owns the session keeps the time for it, as [`DebugSessionStep::held_output`] says. So it does for finding out whether
/// the program stands still ([`DebugSessionStep::should_look_for_standstill`]).
///
/// The session says that the program runs or is paused only once the debugger has said so (AGENTS.md rule 30). When it ends, however it ends, the debugger
/// is ended with it, and the program if it still runs (DEBUGRUN-022, DEBUGRUN-026).
///
/// When the debugger pauses the program at a breakpoint with settings, the session first finds out whether the program pauses there for the user. Until then,
/// and when it goes on, the session stays running and tells of no pause (BREAKPOINT-082).
pub struct DebugSession {
    /// The debugger of this session.
    client: DebugAdapterClient,
    /// The program to hand to the debugger, until that was done.
    launch: Option<LaunchRequest>,
    /// The variables that the program gets besides, which are known only once the debugger was started.
    late_environment: Option<LateEnvironment>,
    /// The state.
    state: DebugSessionState,
    /// How far handing the program to the debugger has come.
    handover: Handover,
    /// The name of the program's process, once the debugger told it.
    process_name: Option<String>,
    /// The identifier of the program's process, once the debugger told it.
    process_id: Option<u32>,
    /// The threads of the program that have started and not ended, as far as the debugger told.
    threads: BTreeSet<DebuggedThreadId>,
    /// The names of the modules that the program has loaded, by the identifiers that the frames have, [`KNOWN_MODULE_LIMIT`] of them at most.
    module_names: BTreeMap<String, String>,
    /// How often the program has paused.
    pause_count: u64,
    /// Tells the answers that were asked for about the present pause when it is over (DEBUGRUN-027).
    pause_watch: PauseWatch,
    /// The numbers of the requests for scopes and variables of the present pause that were not cancelled. Some can have their answer already.
    variable_requests: Vec<u64>,
    /// The expression of the user and the plans that are being evaluated or wait for it.
    evaluations: EvaluationQueue,
    /// What is known of the frames of the thread that paused.
    frames: PausedFrames,
    /// The threads of the paused program, once the debugger has listed them for this pause (DEBUGRUN-168).
    listed_threads: Vec<DebuggedThread>,
    /// Whether the debugger was asked for them in this pause.
    has_asked_for_threads: bool,
    /// The thread that was chosen in this pause in place of the one that paused.
    chosen_thread: Option<DebuggedThreadId>,
    /// The search for the calls of the stopped program, while the debugger is asked for them again at an exception (DEBUGRUN-129).
    replaced_calls: Option<ReplacedCalls>,
    /// The number of the last pause in which no thread was known whose frames could be asked for, until one became known (DEBUGRUN-056).
    pause_without_thread: Option<u64>,
    /// What the session told of the first message of the debugger that was left out, because it was too long or nested too deeply (DEBUGRUN-026).
    told_left_out: Option<DebugSessionEvent>,
    /// The exception that the program paused at, or why the debugger did not tell it, once it has answered.
    exception: Option<Result<Box<ThrownException>, String>>,
    /// The last exception that the program paused at and nothing handles, as far as the debugger told, also once the program has run on.
    unhandled_exception: Option<UnhandledException>,
    /// The breakpoints of each source file that has any, by the file's path.
    breakpoints: BTreeMap<String, FileBreakpoints>,
    /// The place that the program is to run to, until it pauses (DEBUGRUN-120). Its file is among those of the breakpoints for as long.
    destination: Option<RunDestination>,
    /// How often breakpoints of a source file were set in this session.
    breakpoint_revision: u64,
    /// How many answers to breakpoints the debugger still owes.
    awaited_breakpoint_answers: u32,
    /// What the debugger said about breakpoints that it has not named in an answer yet, while it owes such answers: an event may overtake the answer
    /// that tells the identifier it speaks of.
    early_bindings: BTreeMap<AdapterBreakpointId, BreakpointBinding>,
    /// How often something has changed that is known of the breakpoints of a file.
    breakpoint_change_count: u64,
    /// What is remembered of the breakpoints that the program has come to.
    progress: ProgressByBreakpoint,
    /// Why the debugger could not evaluate the condition of a breakpoint, from when it says so until it pauses the program there.
    condition_failures: BTreeMap<AdapterBreakpointId, String>,
    /// What is being found out about the breakpoints at the place where the program stands.
    decision: Option<OpenDecision>,
    /// How many such decisions there were.
    decision_count: u64,
    /// Whether the breakpoints at the place of the present pause are to be looked at once the debugger has listed the frames.
    should_look_around: bool,
    /// How the program is to be let run once the breakpoints at the place of the present pause were looked at (BREAKPOINT-081).
    held_run: Option<HeldRun>,
    /// The pause that the program has left because the debugger said that it runs, until the debugger has answered the command that let it run.
    left_pause: Option<LeftPause>,
    /// The step that the user has asked for, until it has ended or something has paused the program for good.
    step_goal: Option<StepGoal>,
    /// Whether the user wants the program to pause, so that it does not go on from a breakpoint.
    is_pause_wanted: bool,
    /// Whether the debugger was asked to let go of the program, and has neither done nor refused it.
    hold: ProgramHold,
    /// The exceptions that the program is to pause at, once they were chosen (DEBUGRUN-065).
    exception_breaks: Option<ExceptionBreaks>,
    /// How the program ended, once the debugger has told that it did.
    program_exit: Option<ProgramExit>,
    /// Why the program paused the last time, also once it runs on.
    last_pause_reason: Option<PauseReason>,
    /// Whether the program is to run on or take a step, and the debugger has neither answered that nor said that the program runs. The debugger may not have
    /// been asked yet.
    is_resuming: bool,
    /// When the debugger was asked to let the program run on or take a step, until the program has paused again or the debugger has refused.
    asked_to_run_at: Option<Instant>,
    /// How long the program took from there to the pause that it is in.
    elapsed_time: Option<Duration>,
    /// What the program has written since its last line end, until it is handed on.
    unfinished_output: UnfinishedOutput,
    /// Finds out whether the program stands still although the debugger says that it runs.
    standstill: StandstillWatch,
}

/// The end of the program, as the debugger told it.
#[derive(Debug, Clone, Copy)]
struct ProgramExit {
    /// The exit code; `None` when the message was too long to be read (DEBUGRUN-026).
    code: Option<i64>,
}

impl DebugSession {
    /// Starts a session that debugs the program of `launch` with the debugger of `client`, which must not have been used before. The returned step holds the
    /// first answer to wait for.
    pub fn start(client: DebugAdapterClient, launch: LaunchRequest) -> (Self, DebugSessionStep) {
        let session = Self {
            client,
            launch: Some(launch),
            late_environment: None,
            state: DebugSessionState::Starting,
            handover: Handover::Begun,
            process_name: None,
            process_id: None,
            threads: BTreeSet::new(),
            module_names: BTreeMap::new(),
            pause_count: 0,
            pause_watch: PauseWatch::new(),
            variable_requests: Vec::new(),
            evaluations: EvaluationQueue::default(),
            frames: PausedFrames::Unknown,
            listed_threads: Vec::new(),
            has_asked_for_threads: false,
            chosen_thread: None,
            replaced_calls: None,
            pause_without_thread: None,
            told_left_out: None,
            exception: None,
            unhandled_exception: None,
            breakpoints: BTreeMap::new(),
            destination: None,
            breakpoint_revision: 0,
            awaited_breakpoint_answers: 0,
            early_bindings: BTreeMap::new(),
            breakpoint_change_count: 0,
            progress: BTreeMap::new(),
            condition_failures: BTreeMap::new(),
            decision: None,
            decision_count: 0,
            should_look_around: false,
            held_run: None,
            left_pause: None,
            step_goal: None,
            is_pause_wanted: false,
            hold: ProgramHold::Kept,
            exception_breaks: None,
            program_exit: None,
            last_pause_reason: None,
            is_resuming: false,
            asked_to_run_at: None,
            elapsed_time: None,
            unfinished_output: UnfinishedOutput::default(),
            standstill: StandstillWatch::default(),
        };
        let mut step = DebugSessionStep::default();
        session.ask(AdapterRequest::initialize(), AnswerPurpose::Opening, &mut step);
        (session, step)
    }

    /// Gives the program the variables too that are in `environment` when it is handed to the debugger ([`Self::has_begun`]), in place of those of the same
    /// names. That comes after the debugger was started, so what starts it can still put them there.
    pub fn set_late_environment(&mut self, environment: LateEnvironment) {
        self.late_environment = Some(environment);
    }

    /// Returns where the debugger's events arrive. Whoever owns the session hands each of them to [`Self::handle_event`], in order.
    pub fn adapter_events(&self) -> Receiver<DebugAdapterEvent> {
        self.client.events()
    }

    /// Returns the state.
    pub const fn state(&self) -> &DebugSessionState {
        &self.state
    }

    /// Returns whether the session has begun: its debugger was started, has taken up the conversation and was handed the program. Until then the session
    /// is no more than an attempt to start a debugger, and when that fails it ends as [`DebugSessionEnd::DebuggerNotStarted`] (DEBUGRUN-076). A debugger that
    /// says that debugging is over by then ends it as [`DebugSessionEnd::Exited`], which is the end of no program: whoever owns the session asks this first.
    pub const fn has_begun(&self) -> bool {
        self.launch.is_none()
    }

    /// Returns whether nothing is left of the session's debugger: the session has ended, and the debugger's process is gone (DEBUGRUN-029).
    ///
    /// This comes a moment after the end, not with it: the session's end ends the debugger by force and returns at once, and the debugger's client waits
    /// for the process away from the caller's thread.
    pub fn is_debugger_gone(&self) -> bool {
        self.client.is_debugger_gone()
    }

    /// Returns the name of the program's process, once the debugger has told it.
    pub fn process_name(&self) -> Option<&str> {
        self.process_name.as_deref()
    }

    /// Returns whether the debugger has told a thread of the program, by which it can be paused.
    pub fn has_known_thread(&self) -> bool {
        !self.threads.is_empty()
    }

    /// Returns the identifier of the program's process, once the debugger has told it.
    pub const fn process_id(&self) -> Option<u32> {
        self.process_id
    }

    /// Returns whether the paused program is to run on or take a step, and the debugger has neither done nor refused it. When this ends with the program still
    /// in the same pause, the debugger has refused.
    pub const fn is_resuming(&self) -> bool {
        self.is_resuming
    }

    /// Returns whether the debugger was asked to let go of the program ([`Self::detach`]) and has neither done nor refused it.
    pub const fn is_detaching(&self) -> bool {
        matches!(self.hold, ProgramHold::BeingReleased)
    }

    /// Returns whether the program stands still because of the debugger, which says that it runs (DEBUGRUN-130). The state stays that of a running program.
    pub fn is_standing_still(&self) -> bool {
        self.standstill.is_standing_still()
    }

    /// Returns how often the program has paused so far (DEBUGRUN-076).
    pub const fn pause_count(&self) -> u64 {
        self.pause_count
    }

    /// Returns how long the program took from the moment the debugger was asked for a step, or to let it run on, until the debugger had told of the pause
    /// that the program is in (DEBUGRUN-042). The work of the debugger is in it. It is `None` while the program is not paused, and in a pause that no step
    /// and no Continue came before, such as the first one.
    pub const fn elapsed_time(&self) -> Option<Duration> {
        self.elapsed_time
    }

    /// Returns what is known of the frames of the thread that paused (DEBUGRUN-050): nothing while the program is not paused, and after a pause until
    /// the debugger has listed them. A pause of which no thread is known has the reason in place of the frames, until the debugger tells of one (DEBUGRUN-056).
    pub const fn frames(&self) -> &PausedFrames {
        &self.frames
    }

    /// Returns the threads of the paused program in the order in which the debugger lists them, each with its name in one line (DEBUGRUN-168): none while the
    /// program is not paused, and until the debugger has answered to [`Self::list_threads`].
    pub fn listed_threads(&self) -> &[DebuggedThread] {
        &self.listed_threads
    }

    /// Returns the thread whose frames [`Self::frames`] are: the one that was chosen in this pause, or else the one that paused; `None` while the program is
    /// not paused, and when the debugger named none.
    pub fn current_thread(&self) -> Option<DebuggedThreadId> {
        self.chosen_thread.or_else(|| self.stopped_thread())
    }

    /// Returns the thread in which the program has paused; `None` while it is not paused, and when the debugger named none.
    pub const fn stopped_thread(&self) -> Option<DebuggedThreadId> {
        if let DebugSessionState::Paused { thread_id, .. } = &self.state { *thread_id } else { None }
    }

    /// Returns whether another thread than the one that paused was chosen in this pause.
    pub const fn has_chosen_thread(&self) -> bool {
        self.chosen_thread.is_some()
    }

    /// Returns whether the threads of this pause can be asked for and were not. That is so once the frames are known, which are needed first.
    pub fn should_list_threads(&self) -> bool {
        let is_paused = matches!(self.state, DebugSessionState::Paused { .. });
        is_paused && !self.is_resuming && !self.has_asked_for_threads && self.frames != PausedFrames::Unknown
    }

    /// Asks the debugger for the threads of the paused program (DEBUGRUN-168). [`DebugSessionEvent::ThreadsChanged`] tells that they are there. When the
    /// debugger refuses, there are none in this pause.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused.
    pub fn list_threads(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        if !matches!(self.state, DebugSessionState::Paused { .. }) {
            return Err(DebugSessionError::NotPaused { state: self.state.clone() });
        }
        self.has_asked_for_threads = true;
        let mut step = DebugSessionStep::default();
        self.ask_about_pause(AdapterRequest::Threads, AnswerPurpose::ListingThreads { pause_count: self.pause_count }, &mut step);
        Ok(step)
    }

    /// Makes `thread_id` the current thread until the program runs on, and asks the debugger for its frames, which [`DebugSessionEvent::FramesChanged`] tells
    /// (DEBUGRUN-168). What was asked about variables is cancelled. The program stays in the same pause, and its next step is one of this thread. Nothing
    /// changes when it is the current thread already.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, [`DebugSessionError::AlreadyResuming`] when it is to run on already,
    /// [`DebugSessionError::StillListingCalls`] while the calls of a thread are being listed, and [`DebugSessionError::NoSuchThread`] when the debugger has
    /// not listed the thread. Nothing changes then.
    pub fn choose_thread(&mut self, thread_id: DebuggedThreadId) -> Result<DebugSessionStep, DebugSessionError> {
        self.check_can_evaluate()?;
        if self.current_thread() == Some(thread_id) {
            return Ok(DebugSessionStep::default());
        }
        if !self.listed_threads.iter().any(|thread| thread.id == thread_id) {
            return Err(DebugSessionError::NoSuchThread { thread_id });
        }
        if self.frames == PausedFrames::Unknown || self.has_yet_to_look_around() {
            return Err(DebugSessionError::StillListingCalls);
        }
        self.cancel_variables();
        self.chosen_thread = (self.stopped_thread() != Some(thread_id)).then_some(thread_id);
        self.frames = PausedFrames::Unknown;
        let mut step = DebugSessionStep::default();
        step.events.push(DebugSessionEvent::FramesChanged);
        self.ask_for_frames(thread_id, &mut step);
        Ok(step)
    }

    /// Returns the name of the module that the frames call `module_id`, in one line (DEBUGRUN-050); `None` when the debugger has not told of it. A module that
    /// the program has unloaded keeps its name.
    pub fn module_name(&self, module_id: &str) -> Option<&str> {
        self.module_names.get(module_id).map(String::as_str)
    }

    /// Returns the exception that the program paused at (DEBUGRUN-060, DEBUGRUN-072): `None` while the program is not paused at one, and until the
    /// debugger has told of it.
    pub fn exception(&self) -> Option<&ThrownException> {
        self.exception.as_ref()?.as_deref().ok()
    }

    /// Returns, as a sentence for the user, why the exception that the program paused at is not known (DEBUGRUN-125): `None` while the program is not paused
    /// at one, until the debugger has answered, and when it has told of it.
    pub fn untold_exception(&self) -> Option<&str> {
        self.exception.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Returns the exception that the program paused at and nothing handles (DEBUGRUN-063). It stays known when the program runs on, which then ends by it, and
    /// once the session has ended. Until the debugger has told what the program paused at, the exception counts as one that nothing handles, because the
    /// debugger pauses at no other unless it was told to.
    pub const fn unhandled_exception(&self) -> Option<&UnhandledException> {
        self.unhandled_exception.as_ref()
    }

    /// Returns the source files that have breakpoints in this session, each with what is known of them, in the order of the files' paths
    /// (BREAKPOINT-051). There are none once the session has ended.
    pub fn breakpoints(&self) -> impl Iterator<Item = (&SourceFile, &[SessionBreakpoint])> {
        self.breakpoints.values().filter(|file| !file.all().is_empty()).map(|file| (file.source(), file.lines()))
    }

    /// Returns what is known of the breakpoints of the source file at `path`, in the order in which they were set; none when the file has none.
    pub fn breakpoints_of(&self, path: &str) -> &[SessionBreakpoint] {
        self.breakpoints.get(path).map_or(&[], FileBreakpoints::lines)
    }

    /// Returns what is known of the breakpoints on `line` of the source file at `path`, or `None` when none was set there.
    pub fn breakpoint_on(&self, path: &str, line: u32) -> Option<&SessionBreakpoint> {
        self.breakpoints.get(path)?.on(line)
    }

    /// Returns the path of each source file that has breakpoints, with a number that is another one whenever its breakpoints were set or the debugger has said
    /// something of them. So whoever shows them knows which files to look at again.
    pub fn breakpoint_changes(&self) -> impl Iterator<Item = (&str, u64)> {
        self.breakpoints.iter().filter(|(_, file)| !file.all().is_empty()).map(|(path, file)| (path.as_str(), file.change()))
    }

    /// Sets the breakpoints of `source` that are on to `breakpoints`. They take the place of the file's earlier ones (BREAKPOINT-004), but what the session
    /// has counted of those that stay remains. The debugger is told at once, or as soon as it has taken the program, which is before the program starts. Until
    /// it has answered, nothing is known of whether they are bound (BREAKPOINT-013). Nothing happens once the session has ended.
    pub fn set_breakpoints(&mut self, source: SourceFile, breakpoints: Vec<LineBreakpoint>) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        let path = source.path.clone();
        let mut file = FileBreakpoints::new(source, breakpoints);
        file.set_change(self.next_breakpoint_change());
        file.follow_destination(self.destination.as_ref());
        if self.handover == Handover::Done {
            self.tell_breakpoints(&mut file, &mut step);
        }
        if let Some(before) = self.breakpoints.remove(&path) {
            // One that was switched off works again once it is switched on (BREAKPOINT-085).
            let there: HashSet<BreakpointId> = file.all().iter().map(|breakpoint| breakpoint.id).collect();
            for gone in before.all().iter().filter(|gone| !there.contains(&gone.id)) {
                self.progress.entry(gone.id).and_modify(|progress| progress.is_spent = false);
            }
        }
        if !file.is_empty() {
            self.breakpoints.insert(path, file);
        }
        step.events.push(DebugSessionEvent::BreakpointsChanged);
        step
    }

    /// Returns how often the breakpoint `id` was hit in this session (BREAKPOINT-081).
    pub fn hit_count(&self, id: BreakpointId) -> u64 {
        self.progress.get(&id).map_or(0, |progress| progress.hits)
    }

    /// Returns the breakpoints that were hit in this session, each with how often that was. This takes no longer however many were set.
    pub fn hit_counts(&self) -> impl Iterator<Item = (BreakpointId, u64)> {
        self.progress.iter().filter(|(_, progress)| progress.hits > 0).map(|(id, progress)| (*id, progress.hits))
    }

    /// Returns the breakpoints of which [`Self::is_spent`] holds.
    pub fn spent_breakpoints(&self) -> impl Iterator<Item = BreakpointId> {
        self.progress.iter().filter(|(_, progress)| progress.is_spent).map(|(id, _)| *id)
    }

    /// Returns whether the breakpoint `id` has taken effect and is to be switched off for that (BREAKPOINT-085). It does nothing more until it was set without
    /// being among the breakpoints of its file, and then among them again.
    pub fn is_spent(&self, id: BreakpointId) -> bool {
        self.progress.get(&id).is_some_and(|progress| progress.is_spent)
    }

    /// Makes the program pause at the exceptions of `breaks`, in place of those chosen earlier (DEBUGRUN-065, DEBUGRUN-067). The debugger is told at once,
    /// while the program runs as well as while it is paused, or as soon as it has taken the program, which is before the program starts. One that is never
    /// told pauses only at exceptions that nothing handles. When it refuses, the session says so as [`DebugSessionEvent::CommandRefused`]. While the program
    /// runs to a place that is forced, the debugger is told only once it has paused (DEBUGRUN-121). Nothing happens once the session has ended.
    pub fn set_exception_breaks(&mut self, breaks: ExceptionBreaks) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        self.exception_breaks = Some(breaks);
        if self.handover == Handover::Done && !self.is_forced() {
            self.tell_exception_breaks(&mut step);
        }
        step
    }

    /// Asks the debugger for the scopes of the frame `frame_id` of the paused program (VARIABLES-010). Its answer comes as
    /// [`DebugSessionEvent::ScopesListed`], unless the program has run on by then or it was cancelled ([`Self::cancel_variables`]).
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused: the debugger's names for frames hold only while it is.
    pub fn list_scopes(&mut self, frame_id: CallFrameId) -> Result<DebugSessionStep, DebugSessionError> {
        self.ask_for_variables(AdapterRequest::Scopes { frame_id }, AnswerPurpose::ListingScopes { pause_count: self.pause_count, frame_id })
    }

    /// Asks the debugger for variables of `set`: those of a scope, or the members of a value (VARIABLES-004). The first `first` are left out, and at
    /// most `count` are listed, or all for zero (VARIABLES-051). Its answer comes as [`DebugSessionEvent::VariablesListed`], unless the program has
    /// run on by then or it was cancelled ([`Self::cancel_variables`]).
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused: the debugger's names for sets hold only while it is.
    pub fn list_variables(&mut self, set: VariableSetId, first: u32, count: u32) -> Result<DebugSessionStep, DebugSessionError> {
        let purpose = AnswerPurpose::ListingVariables { pause_count: self.pause_count, set, first };
        self.ask_for_variables(AdapterRequest::Variables { set, first, count }, purpose)
    }

    /// Cancels everything that was asked with [`Self::list_scopes`] and [`Self::list_variables`] and has no answer yet, because it is not wanted any more, and
    /// returns whether there was anything. No event tells of it. The debugger learns of it before it gets any later request (DEBUGRUN-027).
    pub fn cancel_variables(&mut self) -> bool {
        mem::take(&mut self.variable_requests).into_iter().filter(|sequence| self.client.cancel(*sequence)).count() > 0
    }

    /// Asks the debugger for the value of `expression` in the frame `frame_id` of the paused program, which can run code of the program and change what it
    /// holds (IMMEDIATE-003). The value comes with its first [`crate::EVALUATED_MEMBER_LIMIT`] members, one level deep (IMMEDIATE-005). It waits
    /// until the plans that were asked for before it are through (EXPREAD-013). However the evaluation ends, [`DebugSessionEvent::ExpressionEvaluated`] tells
    /// so once with `number`, unless it was given up with [`Self::cancel_expression`]. A Continue and a step end it, because they do not wait behind it
    /// (DEBUGRUN-027).
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, [`DebugSessionError::AlreadyResuming`] when it is to run on already, and
    /// [`DebugSessionError::AlreadyEvaluating`] while another expression of the user is evaluated or waits. The debugger is asked nothing then.
    pub fn evaluate(&mut self, number: u64, expression: String, frame_id: CallFrameId) -> Result<DebugSessionStep, DebugSessionError> {
        self.check_can_evaluate()?;
        if self.evaluations.has_expression() {
            return Err(DebugSessionError::AlreadyEvaluating);
        }
        self.evaluations.add_expression(number, expression, frame_id);
        let mut step = DebugSessionStep::default();
        self.go_on_evaluating(&mut step);
        Ok(step)
    }

    /// Gives up the evaluation that [`Self::evaluate`] began, because its answer is not wanted any more, and returns whether there was one. No event tells of
    /// it. What the program has done by then stays done, and it may still be at work: the debugger can take its time with every other answer until it is
    /// through.
    pub fn cancel_expression(&mut self) -> bool {
        self.evaluations.remove_expression(&self.client)
    }

    /// Has the debugger carry out `plan`, by which an expression is evaluated in the frame `frame_id` of the paused program, or something is set (EXPREAD-013).
    /// Whoever calls this has checked the plan (`ReadExpressionOutcome::check_plan`).
    ///
    /// Plans and the user's expression are evaluated one after the other, in the order in which they were asked for. However a plan ends,
    /// [`DebugSessionStep::finished_plans`] tells so exactly once with `number`, which is the caller's own; that can be in the step that this returns. A
    /// Continue and a step end all of them, because they do not wait behind them (DEBUGRUN-027).
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, and [`DebugSessionError::AlreadyResuming`] when it is to run on already. The
    /// plan is not taken then, and nothing tells of its end.
    pub fn evaluate_plan(&mut self, number: u64, plan: EvaluationStep, frame_id: CallFrameId) -> Result<DebugSessionStep, DebugSessionError> {
        self.check_can_evaluate()?;
        self.evaluations.add_plan(number, plan, frame_id);
        let mut step = DebugSessionStep::default();
        self.go_on_evaluating(&mut step);
        Ok(step)
    }

    /// Withdraws the plan `number` if it still waits: it ends as [`PlanAnswer::Withdrawn`], and nothing of it has run. A plan that has begun cannot be
    /// withdrawn, because the debugger does not give up what the program is at; it ends with its answer.
    pub fn withdraw_plan(&mut self, number: u64) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.evaluations.remove_plan(number) {
            step.finished_plans.push(FinishedPlan { number, answer: PlanAnswer::Withdrawn });
        }
        step
    }

    /// Takes `event`, which the debugger reported, and returns what follows from it. Nothing follows once the session has ended. What the debugger reports of a
    /// program before it was handed one is forgotten when the session begins ([`Self::has_begun`]).
    pub fn handle_event(&mut self, event: DebugAdapterEvent) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        if is_sign_of_life(&event) {
            self.note_standstill(StandstillWatch::take_report, &mut step);
        }

        match event {
            DebugAdapterEvent::Initialized => self.hand_over(self.handover.when_ready(), &mut step),
            DebugAdapterEvent::ProcessStarted { name, process_id } => {
                self.process_name = Some(in_one_line(&name));
                self.process_id = process_id;
                if self.state == DebugSessionState::Starting {
                    self.state = DebugSessionState::Running;
                }
                step.events.push(DebugSessionEvent::StateChanged);
            }
            DebugAdapterEvent::Paused { reason, thread_id, text, .. } => {
                self.take_stop(DebuggerStop { reason, thread_id, text }, &mut step);
            }
            DebugAdapterEvent::Resumed { .. } => self.take_running(&mut step),
            DebugAdapterEvent::ThreadStarted { thread_id } => {
                self.threads.insert(thread_id);
                if self.pause_without_thread.take().is_some_and(|pause_count| self.is_of_this_pause(pause_count)) {
                    self.frames = PausedFrames::Unknown;
                    step.events.push(DebugSessionEvent::FramesChanged);
                    self.ask_for_frames(thread_id, &mut step);
                }
            }
            DebugAdapterEvent::ThreadExited { thread_id } => {
                self.threads.remove(&thread_id);
                step.events.push(DebugSessionEvent::ThreadEnded { thread_id });
            }
            DebugAdapterEvent::ModuleLoaded { id, name, path, symbol_status } => {
                if !id.is_empty() && (self.module_names.len() < KNOWN_MODULE_LIMIT || self.module_names.contains_key(&id)) {
                    self.module_names.insert(id, in_one_line(&name));
                }
                step.events.push(DebugSessionEvent::ModuleLoaded { name, path, symbol_status });
            }
            DebugAdapterEvent::ModuleUnloaded { .. } => {}
            DebugAdapterEvent::BreakpointChanged { status } => {
                // Of a breakpoint that is bound the debugger has nothing to say but that it could not evaluate its condition.
                if let (true, Some(message)) = (status.is_bound, &status.message) {
                    self.condition_failures.insert(status.id, message.clone());
                }
                self.rebind(status.id, binding_of(status), &mut step);
            }
            DebugAdapterEvent::BreakpointRemoved { status } => {
                self.rebind(status.id, BreakpointBinding::NotBound { reason: "The debugger dropped the breakpoint.".to_owned() }, &mut step);
            }
            DebugAdapterEvent::Output { category, text } => self.take_output(category, &text, &mut step),
            DebugAdapterEvent::Exited { exit_code } => self.program_exit = Some(ProgramExit { code: Some(exit_code) }),
            DebugAdapterEvent::Terminated => self.take_end_of_debugging(&mut step),
            DebugAdapterEvent::MessageLeftOut { length, event } => self.take_left_out(DebugSessionEvent::MessageLeftOut { length }, event, &mut step),
            DebugAdapterEvent::DeepMessageLeftOut { event } => self.take_left_out(DebugSessionEvent::DeepMessageLeftOut, event, &mut step),
            DebugAdapterEvent::AdapterStopped { reason } => self.fail(&reason, &mut step),
        }
        step
    }

    /// Takes `answer`, the debugger's answer to a request of this session, and returns what follows from it. Nothing follows once the session has ended.
    pub fn handle_answer(&mut self, answer: DebugAnswer) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        let DebugAnswer { purpose, result } = answer;
        if let AnswerPurpose::Evaluating { evaluation } = purpose
            && is_of_the_request_alone(&result)
        {
            self.evaluations.take(evaluation, result, &self.client, &self.pause_watch, &mut step);
            return step;
        }
        match result {
            Ok(response) => self.take_response(purpose, response, &mut step),
            Err(DebugAdapterError::RequestRefused { message, .. }) => self.take_refusal(purpose, &message, &mut step),
            // One long text in a variable is enough for such an answer, so it ends no more than a refusal does (DEBUGRUN-026).
            Err(DebugAdapterError::MessageTooLarge { length, .. }) => {
                if let AnswerPurpose::DescribingException { pause_count } = purpose {
                    self.leave_exception_untold(pause_count, "The text of the exception is too long to show.".to_owned(), &mut step);
                } else {
                    self.take_refusal(purpose, &format!("its answer of {length} bytes was too long"), &mut step);
                }
            }
            // Exceptions of the program that hold each other are enough for such an answer (DEBUGRUN-026).
            Err(DebugAdapterError::MessageNestedTooDeeply { .. }) => {
                if let AnswerPurpose::DescribingException { pause_count } = purpose {
                    self.leave_exception_untold(pause_count, "Too many exceptions are inside each other to show them.".to_owned(), &mut step);
                } else {
                    self.take_refusal(purpose, "its answer was nested too deeply", &mut step);
                }
            }
            // The session wanted the answer no longer, so nothing follows from its absence (DEBUGRUN-027).
            Err(DebugAdapterError::RequestCancelled) => {
                // The user has given an expression up, and what waits behind it can begin.
                if matches!(purpose, AnswerPurpose::Evaluating { .. }) {
                    self.go_on_evaluating(&mut step);
                }
            }
            // The reason is the one that the event of the debugger's end gives, whichever of the two comes first.
            Err(DebugAdapterError::AdapterStopped { reason }) => self.fail(&reason, &mut step),
            Err(
                error @ (DebugAdapterError::StartFailed { .. }
                | DebugAdapterError::ProgramMissing { .. }
                | DebugAdapterError::MalformedHeader { .. }
                | DebugAdapterError::MalformedMessage { .. }
                | DebugAdapterError::ConnectionFailed { .. }),
            ) => self.fail(&error.to_string(), &mut step),
        }
        step
    }

    /// Hands on the text of `category` that is held because its line has not ended, as whoever owns the session asks once nothing has followed it for
    /// [`HELD_OUTPUT_PATIENCE`]. What the program writes next goes on in the same line (DEBUGRUN-006). Nothing happens when no such text is held.
    pub fn show_held_output(&mut self, category: OutputCategory) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        step.events.extend(self.unfinished_output.release(category).map(|text| DebugSessionEvent::Output { category, text }));
        step
    }

    /// Looks whether the program stands still because of the debugger, as whoever owns the session asks when a step has said so
    /// ([`DebugSessionStep::should_look_for_standstill`]) and [`STANDSTILL_LOOK_INTERVAL`] has passed. `processor_time` is what the program has used so far;
    /// without it a program cannot be told from one that waits, so nobody looks until it is let run again (DEBUGRUN-130). Nothing happens when nobody has to
    /// look any more.
    pub fn look_for_standstill(&mut self, processor_time: Option<Duration>) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        let Some(look) = self.standstill.number() else { return step };
        let (Some(used), Some(thread_id)) = (processor_time, self.threads.first().copied()) else {
            self.note_standstill(StandstillWatch::end, &mut step);
            return step;
        };
        self.note_standstill(|standstill| standstill.take_processor_time(used), &mut step);
        let request = AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 1 };
        self.ask(request, AnswerPurpose::LookingForStandstill { look }, &mut step);
        step
    }

    /// Asks the debugger to let the paused program run on (DEBUGRUN-075). The session stays paused until the debugger says that the program runs. What was
    /// asked about scopes and variables is cancelled first; when the debugger refuses, [`DebugSessionEvent::VariablesCancelled`] tells so (DEBUGRUN-027).
    /// While the breakpoints where the program stands were not looked at, the debugger is asked only after that, so that no hit is lost (BREAKPOINT-081).
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, [`DebugSessionError::AlreadyResuming`] when the debugger was asked already
    /// and has not answered, and [`DebugSessionError::NoThreadKnown`] when the debugger never told a thread of the program. Nothing changes then.
    pub fn resume(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        let thread_id = self.thread_to_run_by()?;
        Ok(self.let_run(thread_id, RunWish::Resume))
    }

    /// Asks the debugger to let the paused program run on as [`Self::resume`] does, and to pause it when it comes to `destination` (DEBUGRUN-120). The pause
    /// there is one of a step. The place is no breakpoint: nothing lists it, and it is forgotten as soon as the program pauses anywhere. To a place that is
    /// forced the program runs past breakpoints and thrown exceptions, all of which are as before afterwards (DEBUGRUN-121).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::resume`] returns in the same cases. Nothing changes then.
    pub fn run_to(&mut self, destination: RunDestination) -> Result<DebugSessionStep, DebugSessionError> {
        let thread_id = self.thread_to_run_by()?;
        Ok(self.let_run(thread_id, RunWish::RunTo(destination)))
    }

    /// Makes the program pause when it comes to `destination`, in place of the place that it was to run to before, for a program that is about to be started
    /// (DEBUGRUN-120). The debugger is told as it is told breakpoints. Nothing happens once the session has ended.
    pub fn set_destination(&mut self, destination: RunDestination) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if !self.has_ended() {
            self.head_for(destination, &mut step);
        }
        step
    }

    /// Asks the debugger to let the paused program take a step of `kind` (DEBUGRUN-030, DEBUGRUN-075). The session stays paused until the debugger says
    /// that the program runs, and is paused again once the debugger says that the step has ended, or that something else paused the program before. What was
    /// asked about scopes and variables is cancelled as by [`Self::resume`].
    ///
    /// # Errors
    ///
    /// Returns what [`Self::resume`] returns in the same cases. Nothing changes then.
    pub fn step(&mut self, kind: DebugStepKind) -> Result<DebugSessionStep, DebugSessionError> {
        let thread_id = self.thread_to_run_by()?;
        Ok(self.let_run(thread_id, RunWish::Step(kind)))
    }

    /// Asks the debugger to pause the running program (DEBUGRUN-024). The session keeps running until the debugger says that the program has paused, or until
    /// what is being evaluated at a breakpoint is done.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotRunning`] when the program does not run. Nothing changes then.
    pub fn pause(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        if self.state != DebugSessionState::Running {
            return Err(DebugSessionError::NotRunning { state: self.state.clone() });
        }
        let mut step = DebugSessionStep::default();
        // The program may stand at a breakpoint, or come to one before the debugger pauses it. It does not go on from there then (BREAKPOINT-082).
        self.is_pause_wanted = self.decision.is_some() || self.can_go_on_by_itself();
        if self.decision.as_ref().is_some_and(|open| !matches!(open.stage, DecisionStage::GoingOn)) {
            return Ok(step);
        }
        self.standstill.suspect();
        match self.threads.first() {
            Some(thread_id) => self.ask(AdapterRequest::Pause { thread_id: *thread_id }, AnswerPurpose::Pausing, &mut step),
            None => self.ask(AdapterRequest::Threads, AnswerPurpose::FindingThreadToPause, &mut step),
        }
        Ok(step)
    }

    /// Makes the program forget the place that it was to run to, because another program of the user's session has stopped (DEBUGRUN-155). Nothing happens
    /// without one.
    pub fn cancel_destination(&mut self) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if !self.has_ended() {
            self.forget_destination(&mut step);
        }
        step
    }

    /// Takes that nobody looks at the program any more, because the user has turned to another one (DEBUGRUN-153). The program stays as it is. What is being
    /// evaluated is given up as by [`Self::resume`], and what was asked about scopes and variables is cancelled without an event.
    pub fn leave(&mut self) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if !self.has_ended() {
            self.evaluations.end(EvaluationEnd::RanOn, Some(&self.client), &mut step);
            self.cancel_variables();
        }
        step
    }

    /// Asks the debugger to let go of the program, which then runs on without it (DEBUGRUN-161). The session ends as [`DebugSessionEnd::Detached`] once the
    /// debugger has done so. When it refuses, the session goes on and says so as [`DebugSessionEvent::CommandRefused`]. Nothing more happens when it was asked
    /// already.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotRunning`] when the program was not started yet or the session has ended. Nothing changes then.
    pub fn detach(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        if matches!(self.state, DebugSessionState::Starting | DebugSessionState::Ended(_)) {
            return Err(DebugSessionError::NotRunning { state: self.state.clone() });
        }
        let mut step = DebugSessionStep::default();
        if self.is_detaching() {
            return Ok(step);
        }
        self.evaluations.end(EvaluationEnd::RanOn, Some(&self.client), &mut step);
        let has_cancelled = self.cancel_variables();
        self.hold = ProgramHold::BeingReleased;
        self.ask(AdapterRequest::Disconnect { should_end_program: false }, AnswerPurpose::Detaching { has_cancelled }, &mut step);
        Ok(step)
    }

    /// Ends the session at once: the debugger and the program are ended by force, without a question (DEBUGRUN-022). Nothing happens when the session has
    /// ended already.
    pub fn stop(&mut self) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        self.end(DebugSessionEnd::Stopped, &mut step);
        step
    }
}

impl DebugSession {
    /// Returns whether the session is over.
    const fn has_ended(&self) -> bool {
        matches!(self.state, DebugSessionState::Ended(_))
    }

    /// Takes that the debugger lets the program run, and has somebody look whether it does, when it can stand still. While the breakpoints are looked at where
    /// the debugger has paused it, it does not run.
    fn begin_look_for_standstill(&mut self, step: &mut DebugSessionStep) {
        if self.state == DebugSessionState::Running && self.decision.is_none() {
            step.should_look_for_standstill |= self.standstill.begin();
        }
    }

    /// Lets the watch for a standstill take note of something as `take` does, and tells when the program stands still since or does so no longer.
    fn note_standstill(&mut self, take: impl FnOnce(&mut StandstillWatch), step: &mut DebugSessionStep) {
        let before = self.standstill.is_standing_still();
        take(&mut self.standstill);
        if self.standstill.is_standing_still() != before {
            step.events.push(DebugSessionEvent::StandstillChanged);
        }
    }

    /// Returns the thread by which the paused program is let run: the one that was chosen, the one that paused, or one that the debugger told before.
    ///
    /// # Errors
    ///
    /// Returns why the program cannot be let run now.
    fn thread_to_run_by(&self) -> Result<DebuggedThreadId, DebugSessionError> {
        self.check_can_evaluate()?;
        self.current_thread().or_else(|| self.threads.first().copied()).ok_or(DebugSessionError::NoThreadKnown)
    }

    /// Lets the paused program run by `thread_id` as `wish` says: at once, or as soon as the breakpoints where it stands were looked at. What was asked about
    /// variables is cancelled at once either way.
    fn let_run(&mut self, thread_id: DebuggedThreadId, wish: RunWish) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        self.evaluations.end(EvaluationEnd::RanOn, Some(&self.client), &mut step);
        let held = HeldRun { thread_id, wish, has_cancelled: self.cancel_variables() };
        self.is_resuming = true;
        if self.has_yet_to_look_around() {
            self.held_run = Some(held);
        } else {
            self.ask_to_run(held, &mut step);
        }
        step
    }

    /// Asks the debugger for the command that waited until the breakpoints where the program stands were looked at, if there is one and they were.
    fn ask_for_held_run(&mut self, step: &mut DebugSessionStep) {
        if !self.has_yet_to_look_around()
            && let Some(held) = self.held_run.take()
        {
            self.ask_to_run(held, step);
        }
    }

    /// Asks the debugger to let the paused program run as `held` says.
    fn ask_to_run(&mut self, held: HeldRun, step: &mut DebugSessionStep) {
        let HeldRun { thread_id, wish, has_cancelled } = held;
        // A feature can have asked for variables while the command waited.
        let has_cancelled = self.cancel_variables() || has_cancelled;
        self.step_goal = None;
        match wish {
            RunWish::Resume => {}
            RunWish::RunTo(destination) => self.head_for(destination, step),
            RunWish::Step(kind) => {
                self.ask_for_step(kind, thread_id, has_cancelled, step);
                return;
            }
        }
        self.ask(AdapterRequest::Resume { thread_id }, AnswerPurpose::Resuming { pause_count: self.pause_count, has_cancelled }, step);
        self.asked_to_run_at = Some(Instant::now());
    }

    /// Asks the debugger to let `thread_id` take a step of `kind`. `has_cancelled` says whether requests about variables were cancelled for that.
    fn ask_for_step(&mut self, kind: DebugStepKind, thread_id: DebuggedThreadId, has_cancelled: bool, step: &mut DebugSessionStep) {
        let call_count = if let PausedFrames::Listed { total_count, .. } = &self.frames { *total_count } else { None };
        if call_count.is_none() && self.has_settings() {
            let request = AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 1 };
            self.ask(request, AnswerPurpose::CountingCalls { pause_count: self.pause_count }, step);
        }
        self.step_goal = Some(StepGoal::new(kind, thread_id, call_count));
        self.ask(step_request(kind, thread_id), AnswerPurpose::Stepping { pause_count: self.pause_count, has_cancelled }, step);
        self.asked_to_run_at = Some(Instant::now());
    }

    /// Sends `request` to the debugger, and adds its answer, which is for `purpose`, to what `step` waits for. The answer stays wanted until it comes: this is
    /// for what a command asks and for what the debugger is told (DEBUGRUN-027).
    fn ask(&self, request: AdapterRequest, purpose: AnswerPurpose, step: &mut DebugSessionStep) {
        step.pending.push(PendingDebugAnswer::new(purpose, self.client.request(request)));
    }

    /// Sends `request`, which asks about the pause that the program is in, to the debugger, and adds its answer, which is for `purpose`, to what `step`
    /// waits for. The answer is wanted only while that pause lasts: when it is over first, the request is cancelled (DEBUGRUN-027).
    fn ask_about_pause(&self, request: AdapterRequest, purpose: AnswerPurpose, step: &mut DebugSessionStep) {
        step.pending.push(PendingDebugAnswer::about_pause(purpose, self.client.request(request), self.pause_watch.clone()));
    }

    /// Sends `request`, which asks for scopes or variables, to the debugger when the program is paused, keeps its number so that it can be cancelled, and
    /// returns the step that waits for its answer, which is for `purpose`.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused.
    fn ask_for_variables(&mut self, request: AdapterRequest, purpose: AnswerPurpose) -> Result<DebugSessionStep, DebugSessionError> {
        if !matches!(self.state, DebugSessionState::Paused { .. }) {
            return Err(DebugSessionError::NotPaused { state: self.state.clone() });
        }
        let response = self.client.request(request);
        self.variable_requests.push(response.sequence());
        let mut step = DebugSessionStep::default();
        step.pending.push(PendingDebugAnswer::about_pause(purpose, response, self.pause_watch.clone()));
        Ok(step)
    }

    /// Checks that the program is paused and stays so, by which something can be evaluated.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, and [`DebugSessionError::AlreadyResuming`] when it is to run on already.
    fn check_can_evaluate(&self) -> Result<(), DebugSessionError> {
        if !matches!(self.state, DebugSessionState::Paused { .. }) {
            return Err(DebugSessionError::NotPaused { state: self.state.clone() });
        }
        if self.is_resuming { Err(DebugSessionError::AlreadyResuming) } else { Ok(()) }
    }

    /// Goes on with what waits to be evaluated, unless something is.
    fn go_on_evaluating(&mut self, step: &mut DebugSessionStep) {
        self.evaluations.go_on(&self.client, &self.pause_watch, step);
    }

    /// Returns whether an answer that was asked for when the program had paused `pause_count` times speaks of the program as it stands.
    fn is_of_this_pause(&self, pause_count: u64) -> bool {
        pause_count == self.pause_count && matches!(self.state, DebugSessionState::Paused { .. })
    }

    /// Tells the debugger the breakpoints of `file`.
    fn tell_breakpoints(&mut self, file: &mut FileBreakpoints, step: &mut DebugSessionStep) {
        self.breakpoint_revision = self.breakpoint_revision.saturating_add(1);
        self.awaited_breakpoint_answers = self.awaited_breakpoint_answers.saturating_add(1);
        let request = file.tell(self.breakpoint_revision, &self.progress);
        self.ask(request, AnswerPurpose::SettingBreakpoints { revision: self.breakpoint_revision }, step);
    }

    /// Returns whether the program runs to a place whatever is on the way.
    fn is_forced(&self) -> bool {
        self.destination.as_ref().is_some_and(|destination| destination.is_forced)
    }

    /// Makes `destination` the place that the program is to run to, by the name by which the debugger knows its file already.
    fn head_for(&mut self, mut destination: RunDestination, step: &mut DebugSessionStep) {
        if let Some(file) = self.breakpoints.values().find(|file| file.is_of(&destination.source.path)) {
            destination.source = file.source().clone();
        }
        let source = destination.source.clone();
        self.breakpoints.entry(source.path.clone()).or_insert_with(|| FileBreakpoints::new(source, Vec::new()));
        self.change_destination(Some(destination), step);
    }

    /// Makes `destination` the place that the program is to run to, puts it among the breakpoints of its file and nowhere else, and tells the debugger what has
    /// changed.
    fn change_destination(&mut self, destination: Option<RunDestination>, step: &mut DebugSessionStep) {
        let was_forced = self.is_forced();
        self.destination = destination;
        for file in self.breakpoints.values_mut() {
            file.follow_destination(self.destination.as_ref());
        }
        if self.is_forced() != was_forced && self.handover == Handover::Done {
            self.tell_exception_breaks(step);
        }
        self.tell_changed(step);
        self.breakpoints.retain(|_, file| !file.is_empty());
    }

    /// Forgets the place that the program was to run to, for the debugger too.
    fn forget_destination(&mut self, step: &mut DebugSessionStep) {
        if self.destination.is_some() {
            self.change_destination(None, step);
        }
    }

    /// Tells the debugger the breakpoints of each file of which it has to know something else than it was told, such as those that have waited for one that has
    /// taken effect by now (BREAKPOINT-086).
    fn tell_changed(&mut self, step: &mut DebugSessionStep) {
        if self.handover != Handover::Done {
            return;
        }
        let mut files = mem::take(&mut self.breakpoints);
        for file in files.values_mut() {
            if file.has_to_be_told(&self.progress) {
                self.tell_breakpoints(file, step);
            }
        }
        self.breakpoints = files;
    }

    /// Tells the debugger the exceptions that the program is to pause at, once they were chosen: none of them while it runs to a place whatever is on the way.
    fn tell_exception_breaks(&self, step: &mut DebugSessionStep) {
        if let Some(chosen) = &self.exception_breaks {
            let breaks = if self.is_forced() { ExceptionBreaks::default() } else { chosen.clone() };
            self.ask(AdapterRequest::set_exception_breakpoints(&breaks), AnswerPurpose::SettingExceptionBreaks, step);
        }
    }

    /// Takes that the debugger has answered, one way or the other, to breakpoints that it was told as `revision`, and returns the file they are of,
    /// unless its breakpoints were set again since. What the debugger said early holds only as long as it owes such an answer.
    fn answered_breakpoints(&mut self, revision: u64) -> Option<&mut FileBreakpoints> {
        self.awaited_breakpoint_answers = self.awaited_breakpoint_answers.saturating_sub(1);
        self.breakpoints.values_mut().find(|file| file.revision() == revision)
    }

    /// Returns the number of a change of what is known of the breakpoints of a file, which no other change has.
    const fn next_breakpoint_change(&mut self) -> u64 {
        self.breakpoint_change_count = self.breakpoint_change_count.saturating_add(1);
        self.breakpoint_change_count
    }

    /// Keeps what the debugger says in `statuses` about the breakpoints that it was told as `revision`. When it does not answer for each of them, none
    /// counts as bound (AGENTS.md rule 30).
    fn take_breakpoint_statuses(&mut self, revision: u64, statuses: Vec<BreakpointStatus>, step: &mut DebugSessionStep) {
        let mut early_bindings = mem::take(&mut self.early_bindings);
        let change = self.next_breakpoint_change();
        if let Some(file) = self.answered_breakpoints(revision) {
            file.take_statuses(statuses, &mut early_bindings);
            file.set_change(change);
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        }
        if self.awaited_breakpoint_answers > 0 {
            self.early_bindings = early_bindings;
        }
    }

    /// Keeps `binding` as what the debugger says now about the breakpoint that it knows as `id`. While the debugger owes an answer to breakpoints, the
    /// identifier may be one that this answer is about to tell, so it is kept for then.
    fn rebind(&mut self, id: AdapterBreakpointId, binding: BreakpointBinding, step: &mut DebugSessionStep) {
        let change = self.next_breakpoint_change();
        let rebound = self.breakpoints.values_mut().try_fold(binding, |wanted, file| match file.rebind(id, wanted) {
            Ok(before) => {
                file.set_change(change);
                ControlFlow::Break(before)
            }
            Err(wanted) => ControlFlow::Continue(wanted),
        });
        match rebound {
            ControlFlow::Break(_) => step.events.push(DebugSessionEvent::BreakpointsChanged),
            ControlFlow::Continue(early) => {
                if self.awaited_breakpoint_answers > 0 {
                    self.early_bindings.insert(id, early);
                }
            }
        }
    }

    /// Takes that handing the program over has come to `next`, and tells the debugger that nothing more is to be set, which lets the program start, when
    /// it has come there just now.
    fn hand_over(&mut self, next: Handover, step: &mut DebugSessionStep) {
        let is_newly_done = next == Handover::Done && self.handover != Handover::Done;
        self.handover = next;
        if is_newly_done {
            let mut files = mem::take(&mut self.breakpoints);
            for file in files.values_mut() {
                self.tell_breakpoints(file, step);
            }
            self.breakpoints = files;
            self.tell_exception_breaks(step);
            self.ask(AdapterRequest::ConfigurationDone, AnswerPurpose::Configuring, step);
        }
    }

    /// Takes that the debugger says that the paused program runs. While it still owes the answer to the command for that, the pause is kept, because it can
    /// refuse the command all the same (DEBUGRUN-076).
    fn take_running(&mut self, step: &mut DebugSessionStep) {
        if let DebugSessionState::Paused { reason, thread_id, text } = &self.state
            && self.is_resuming
        {
            let stopped = DebuggerStop { reason: *reason, thread_id: *thread_id, text: text.clone() };
            self.left_pause =
                Some(LeftPause { stopped, elapsed_time: self.elapsed_time, exception: self.exception.clone(), chosen_thread: self.chosen_thread });
        }
        self.run_on(step);
        self.begin_look_for_standstill(step);
    }

    /// Takes that the program is in the pause `left` again, which it had left only in the words of the debugger, and asks anew for what the session no longer
    /// knows of it (DEBUGRUN-076).
    fn return_to(&mut self, left: LeftPause, step: &mut DebugSessionStep) {
        let LeftPause { stopped: DebuggerStop { reason, thread_id, text }, elapsed_time, exception, chosen_thread } = left;
        self.standstill.end();
        self.state = DebugSessionState::Paused { reason, thread_id, text };
        self.elapsed_time = elapsed_time;
        let is_told = exception.is_some();
        self.exception = exception;
        self.chosen_thread = chosen_thread;
        step.events.push(DebugSessionEvent::StateChanged);
        self.ask_for_frames_of_pause(chosen_thread.or(thread_id), step);
        if reason == PauseReason::Exception && !is_told {
            self.ask_for_exception(thread_id, step);
        }
    }

    /// Takes that the paused program runs again, as the debugger said.
    fn run_on(&mut self, step: &mut DebugSessionStep) {
        if matches!(self.state, DebugSessionState::Paused { .. }) {
            self.is_resuming = false;
            self.state = DebugSessionState::Running;
            step.events.push(DebugSessionEvent::StateChanged);
            self.leave_pause(step);
        }
    }

    /// Takes `response`, with which the debugger did what was asked for `purpose`.
    fn take_response(&mut self, purpose: AnswerPurpose, response: AdapterResponse, step: &mut DebugSessionStep) {
        match purpose {
            AnswerPurpose::Opening => self.begin(step),
            AnswerPurpose::Launching => self.hand_over(self.handover.when_taken(), step),
            AnswerPurpose::Detaching { .. } => self.end(DebugSessionEnd::Detached, step),
            // The debugger lets the program go when it answers this, and some tell nothing of the program's process (DEBUGRUN-076).
            AnswerPurpose::Configuring => {
                if self.state == DebugSessionState::Starting {
                    self.state = DebugSessionState::Running;
                    step.events.push(DebugSessionEvent::StateChanged);
                }
            }
            // An evaluation takes its answers itself.
            AnswerPurpose::Pausing | AnswerPurpose::SettingExceptionBreaks | AnswerPurpose::Evaluating { .. } => {}
            AnswerPurpose::Resuming { pause_count, .. } | AnswerPurpose::Stepping { pause_count, .. } => {
                if pause_count == self.pause_count {
                    self.left_pause = None;
                    self.run_on(step);
                    self.begin_look_for_standstill(step);
                }
            }
            AnswerPurpose::FindingThreadToPause => self.pause_one_of(response, step),
            AnswerPurpose::ListingFrames { pause_count } => {
                let frames = listed_frames(response);
                self.take_frames(pause_count, frames, step);
            }
            AnswerPurpose::ListingThreads { pause_count } => self.take_threads(pause_count, response, step),
            AnswerPurpose::DescribingException { pause_count } => {
                if self.is_of_this_pause(pause_count)
                    && let AdapterResponse::Exception(thrown) = response
                {
                    self.unhandled_exception = UnhandledException::of(&thrown);
                    self.exception = Some(Ok(thrown));
                    step.events.push(DebugSessionEvent::ExceptionChanged);
                }
            }
            AnswerPurpose::ListingScopes { pause_count, frame_id } => {
                let listed = if let AdapterResponse::Scopes(scopes) = response { Ok(scopes) } else { Err("The debugger did not list the scopes.".to_owned()) };
                self.tell_scopes(pause_count, frame_id, listed, step);
            }
            AnswerPurpose::ListingVariables { pause_count, set, first } => {
                if self.is_of_this_pause(pause_count) {
                    let variables = if let AdapterResponse::Variables(variables) = response {
                        Ok(variables)
                    } else {
                        Err("The debugger did not list the variables.".to_owned())
                    };
                    step.events.push(DebugSessionEvent::VariablesListed { set, first, variables });
                }
            }
            AnswerPurpose::SettingBreakpoints { revision } => {
                let statuses = if let AdapterResponse::Breakpoints(statuses) = response { statuses } else { Vec::new() };
                self.take_breakpoint_statuses(revision, statuses, step);
            }
            AnswerPurpose::Deciding { decision } => self.take_decision_answer(decision, Ok(response), step),
            AnswerPurpose::LookingForStandstill { look } => step.should_look_for_standstill |= self.standstill.take_calls(look),
            AnswerPurpose::CountingCalls { pause_count } => {
                if let (true, Some(goal)) = (pause_count == self.pause_count, &mut self.step_goal) {
                    goal.set_begun_at(call_count_of(&response));
                }
            }
        }
    }

    /// Keeps the threads that `response` lists, at most [`LISTED_THREAD_LIMIT`], when they were asked for in the present pause (DEBUGRUN-168).
    fn take_threads(&mut self, pause_count: u64, response: AdapterResponse, step: &mut DebugSessionStep) {
        if self.is_of_this_pause(pause_count)
            && let AdapterResponse::Threads(threads) = response
        {
            let kept = threads.into_iter().take(LISTED_THREAD_LIMIT);
            self.listed_threads = kept.map(|thread| DebuggedThread { id: thread.id, name: in_one_line(&thread.name) }).collect();
            step.events.push(DebugSessionEvent::ThreadsChanged);
        }
    }

    /// Keeps `frames` as what is known of the frames, when they are of the pause that the program is in: `pause_count` says after which pause they were
    /// asked for. At an exception the debugger is asked again when they are not the calls of the stopped program (DEBUGRUN-129).
    fn take_frames(&mut self, pause_count: u64, frames: PausedFrames, step: &mut DebugSessionStep) {
        if !self.is_of_this_pause(pause_count) {
            return;
        }
        match self.search_calls(frames) {
            CallSearch::GoesOn(replaced) => {
                self.ask_about_pause(replaced.request(), AnswerPurpose::ListingFrames { pause_count }, step);
                self.replaced_calls = Some(replaced);
            }
            CallSearch::Over(known) => {
                self.frames = known;
                step.events.push(DebugSessionEvent::FramesChanged);
                if mem::take(&mut self.should_look_around) {
                    self.look_around(step);
                }
                self.ask_for_held_run(step);
            }
        }
    }

    /// Takes `frames`, an answer about the frames of the present pause, into the search for the calls of the stopped program, which only a pause at an
    /// exception needs, and only for the thread that threw it (DEBUGRUN-129).
    fn search_calls(&mut self, frames: PausedFrames) -> CallSearch {
        if let Some(replaced) = self.replaced_calls.take() {
            return replaced.take(frames);
        }
        if self.has_chosen_thread() {
            return CallSearch::Over(frames);
        }
        let DebugSessionState::Paused { reason: PauseReason::Exception, thread_id, .. } = &self.state else { return CallSearch::Over(frames) };
        match thread_id.or_else(|| self.threads.first().copied()) {
            Some(listed_thread) => ReplacedCalls::search(listed_thread, frames),
            None => CallSearch::Over(frames),
        }
    }

    /// Takes that the pause which the program was in is over while the session goes on: what was asked about that pause is wanted no longer
    /// (DEBUGRUN-027), and what was known of it is forgotten. A session that ends does not come here: its debugger ends with it, so nothing is cancelled.
    fn leave_pause(&mut self, step: &mut DebugSessionStep) {
        mem::replace(&mut self.pause_watch, PauseWatch::new()).end();
        self.variable_requests.clear();
        self.evaluations.end(EvaluationEnd::RanOn, Some(&self.client), step);
        self.replaced_calls = None;
        self.should_look_around = false;
        self.held_run = None;
        self.drop_decision(step);
        self.forget_pause(step);
    }

    /// Hands the program to the debugger, with which the session begins, unless that was done. Everything that the debugger has told of a program so far is
    /// forgotten, because it cannot know anything of this one yet (DEBUGRUN-076).
    fn begin(&mut self, step: &mut DebugSessionStep) {
        let Some(mut launch) = self.launch.take() else { return };
        let late_environment = self.late_environment.take();
        launch.environment.extend(late_environment.as_ref().and_then(|late| late.get()).cloned().into_iter().flatten());
        self.leave_pause(step);
        self.state = DebugSessionState::Starting;
        self.process_name = None;
        self.process_id = None;
        self.threads.clear();
        self.pause_count = 0;
        self.left_pause = None;
        self.program_exit = None;
        self.last_pause_reason = None;
        self.unhandled_exception = None;
        self.ask(AdapterRequest::Launch(launch), AnswerPurpose::Launching, step);
        step.events.push(DebugSessionEvent::StateChanged);
    }

    /// Forgets the time, the threads, the frames and the exception, which hold only while the program stands still, and says so for the last three when they
    /// were known.
    fn forget_pause(&mut self, step: &mut DebugSessionStep) {
        self.elapsed_time = None;
        self.has_asked_for_threads = false;
        self.chosen_thread = None;
        if !mem::take(&mut self.listed_threads).is_empty() {
            step.events.push(DebugSessionEvent::ThreadsChanged);
        }
        if self.frames != PausedFrames::Unknown {
            self.frames = PausedFrames::Unknown;
            step.events.push(DebugSessionEvent::FramesChanged);
        }
        if self.exception.take().is_some() {
            step.events.push(DebugSessionEvent::ExceptionChanged);
        }
    }

    /// Pauses the running program by the first of the threads that `response` lists, and says that it could not be paused when there is none.
    fn pause_one_of(&self, response: AdapterResponse, step: &mut DebugSessionStep) {
        let reason = if let AdapterResponse::Threads(threads) = response {
            let Some(thread) = threads.first() else {
                step.events.push(DebugSessionEvent::CommandRefused { reason: "The program could not be paused: it has no thread.".to_owned() });
                return;
            };
            if self.state == DebugSessionState::Running {
                self.ask(AdapterRequest::Pause { thread_id: thread.id }, AnswerPurpose::Pausing, step);
            }
            return;
        } else {
            "The program could not be paused: the debugger did not tell its threads."
        };
        step.events.push(DebugSessionEvent::CommandRefused { reason: reason.to_owned() });
    }

    /// Takes that the debugger refused what was asked for `purpose`, saying `message`, or that its answer was no use for the reason `message`. A program that
    /// the debugger does not take or start ends the session; a refused command leaves it as it was (DEBUGRUN-026, DEBUGRUN-075). The words are one short line
    /// wherever they are told (DEBUGRUN-083).
    fn take_refusal(&mut self, purpose: AnswerPurpose, message: &str, step: &mut DebugSessionStep) {
        let message = in_one_line(message);
        match purpose {
            AnswerPurpose::Opening | AnswerPurpose::Launching | AnswerPurpose::Configuring => {
                self.end_as_failed(format!("The debugger could not start the program: {message}"), step);
            }
            AnswerPurpose::Detaching { has_cancelled } => {
                self.hold = ProgramHold::Kept;
                if has_cancelled && matches!(self.state, DebugSessionState::Paused { .. }) {
                    step.events.push(DebugSessionEvent::VariablesCancelled);
                }
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not be detached: {message}") });
            }
            AnswerPurpose::Resuming { pause_count, has_cancelled } => {
                if pause_count == self.pause_count {
                    self.forget_destination(step);
                }
                self.stay_paused(pause_count, has_cancelled, step);
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not run on: {message}") });
            }
            AnswerPurpose::Stepping { pause_count, has_cancelled } => {
                self.stay_paused(pause_count, has_cancelled, step);
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The step could not be taken: {message}") });
            }
            AnswerPurpose::Pausing | AnswerPurpose::FindingThreadToPause => {
                self.is_pause_wanted = false;
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not be paused: {message}") });
            }
            AnswerPurpose::ListingFrames { pause_count } => {
                let frames = PausedFrames::Refused { reason: format!("The debugger could not list the frames: {message}") };
                self.take_frames(pause_count, frames, step);
            }
            AnswerPurpose::DescribingException { pause_count } => {
                self.leave_exception_untold(pause_count, format!("The debugger did not tell the exception: {message}"), step);
            }
            // How far a step has come is not known then, which counts only when a breakpoint interrupts it. An evaluation takes its answers itself.
            // Without the threads, the number of the current one is known all the same.
            AnswerPurpose::CountingCalls { .. } | AnswerPurpose::Evaluating { .. } | AnswerPurpose::ListingThreads { .. } => {}
            AnswerPurpose::Deciding { decision } => self.take_decision_answer(decision, Err(message), step),
            AnswerPurpose::LookingForStandstill { look } => self.note_standstill(|standstill| standstill.take_refusal(look), step),
            AnswerPurpose::ListingScopes { pause_count, frame_id } => {
                self.tell_scopes(pause_count, frame_id, Err(format!("The debugger could not list the scopes: {message}")), step);
            }
            AnswerPurpose::ListingVariables { pause_count, set, first } => {
                if self.is_of_this_pause(pause_count) {
                    let variables = Err(format!("The debugger could not list the variables: {message}"));
                    step.events.push(DebugSessionEvent::VariablesListed { set, first, variables });
                }
            }
            AnswerPurpose::SettingBreakpoints { revision } => {
                let change = self.next_breakpoint_change();
                if let Some(file) = self.answered_breakpoints(revision) {
                    file.set_change(change);
                    file.mark_not_bound(&format!("The debugger did not take the breakpoint: {message}"));
                    step.events.push(DebugSessionEvent::BreakpointsChanged);
                }
            }
            AnswerPurpose::SettingExceptionBreaks => {
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The debugger did not take the exceptions to pause at: {message}") });
            }
        }
    }

    /// Tells the `scopes` of the frame `frame_id`, or why there are none, when the pause `pause_count` is the present one.
    fn tell_scopes(&self, pause_count: u64, frame_id: CallFrameId, scopes: Result<Vec<VariableScope>, String>, step: &mut DebugSessionStep) {
        if self.is_of_this_pause(pause_count) {
            step.events.push(DebugSessionEvent::ScopesListed { frame_id, scopes });
        }
    }

    /// Keeps `reason` as why the exception that the program is paused at is not known, when the pause `pause_count` is the present one (DEBUGRUN-125).
    fn leave_exception_untold(&mut self, pause_count: u64, reason: String, step: &mut DebugSessionStep) {
        if self.is_of_this_pause(pause_count) {
            self.exception = Some(Err(reason));
            step.events.push(DebugSessionEvent::ExceptionChanged);
        }
    }

    /// Takes that the debugger refused to let the program run from the pause `pause_count`. If that is the last one, the program stays in it, or is in it again
    /// when the debugger had said that it runs. When requests were cancelled for that, as `has_cancelled` says, what they asked can be asked again
    /// (DEBUGRUN-027).
    fn stay_paused(&mut self, pause_count: u64, has_cancelled: bool, step: &mut DebugSessionStep) {
        if pause_count == self.pause_count {
            self.is_resuming = false;
            self.asked_to_run_at = None;
            if let Some(left) = self.left_pause.take() {
                self.return_to(left, step);
            } else if has_cancelled {
                step.events.push(DebugSessionEvent::VariablesCancelled);
            }
        }
    }

    /// Takes `text`, which was written in `category`, and hands on the whole lines that the category has written by now, and an unfinished one that has
    /// become long (DEBUGRUN-006).
    fn take_output(&mut self, category: OutputCategory, text: &str, step: &mut DebugSessionStep) {
        step.events.extend(self.unfinished_output.take(category, text).map(|written| DebugSessionEvent::Output { category, text: written }));
        step.held_output = self.unfinished_output.is_held(category).then_some(category);
    }

    /// Takes what is known of `event`, whose message was not read: the program has paused, runs on or has ended all the same. The first such message of the
    /// session is told, with `telling` (DEBUGRUN-026).
    fn take_left_out(&mut self, telling: DebugSessionEvent, event: LeftOutEvent, step: &mut DebugSessionStep) {
        if self.told_left_out.is_none() {
            self.told_left_out = Some(telling.clone());
            step.events.push(telling);
        }
        match event {
            LeftOutEvent::Paused => self.take_stop(DebuggerStop { reason: PauseReason::Unknown, thread_id: None, text: None }, step),
            LeftOutEvent::Resumed => self.take_running(step),
            LeftOutEvent::Exited => self.program_exit = Some(ProgramExit { code: None }),
            LeftOutEvent::Terminated => self.take_end_of_debugging(step),
            LeftOutEvent::Other => {}
        }
    }

    /// Takes that the debugger says that debugging is over: the program has ended, unless the debugger is letting go of it, of which its answer tells.
    fn take_end_of_debugging(&mut self, step: &mut DebugSessionStep) {
        if !self.is_detaching() || self.program_exit.is_some() {
            self.end(self.exited(), step);
        }
    }

    /// Ends the session because the debugger stopped, for `reason`, which can hold words of the debugger.
    fn fail(&mut self, reason: &str, step: &mut DebugSessionStep) {
        self.end_as_failed(in_one_line(reason), step);
    }

    /// Ends the session because the debugger stopped or refused the program, for `reason`, in which the words of the debugger are one short line
    /// (DEBUGRUN-083). When the program had ended by then, it ended by itself; when the debugger was never handed the program, it was not started; and when it
    /// had let go of the program, that runs on.
    fn end_as_failed(&mut self, reason: String, step: &mut DebugSessionStep) {
        let end = match self.program_exit {
            _ if !self.has_begun() => DebugSessionEnd::DebuggerNotStarted { reason },
            Some(_) => self.exited(),
            None if self.client.has_let_program_go() => DebugSessionEnd::Detached,
            None => DebugSessionEnd::DebuggerFailed { reason },
        };
        self.end(end, step);
    }

    /// Returns the end of a program that ended by itself. The pinned debugger tells the exit code 0 for a program that an unhandled exception ended, so a 0 is
    /// not passed on after one: it would make a crash look like a success (DEBUGRUN-063). A last pause without a reason may have been at one (DEBUGRUN-026).
    fn exited(&self) -> DebugSessionEnd {
        let may_have_crashed = self.unhandled_exception.is_some() || self.last_pause_reason == Some(PauseReason::Unknown);
        let told_code = self.program_exit.and_then(|exit| exit.code);
        DebugSessionEnd::Exited { exit_code: told_code.filter(|code| *code != 0 || !may_have_crashed) }
    }

    /// Ends the session as `end` says, unless it has ended: hands on what was left of the lines that were being written, and ends the debugger with
    /// everything it started.
    fn end(&mut self, end: DebugSessionEnd, step: &mut DebugSessionStep) {
        if self.has_ended() {
            return;
        }
        step.events.extend(self.unfinished_output.release_all().map(|(category, text)| DebugSessionEvent::Output { category, text }));
        self.client.stop();
        self.standstill.end();
        self.is_resuming = false;
        self.decision = None;
        self.held_run = None;
        self.left_pause = None;
        self.state = DebugSessionState::Ended(end);
        step.events.push(DebugSessionEvent::StateChanged);
        self.evaluations.end(EvaluationEnd::SessionEnded, None, step);
        self.forget_pause(step);
        self.early_bindings.clear();
        self.destination = None;
        if !self.breakpoints.is_empty() {
            self.breakpoints.clear();
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        }
    }
}

/// What the session does with the breakpoints at which the debugger pauses the program (BREAKPOINT-081 to BREAKPOINT-086).
impl DebugSession {
    /// Returns whether a breakpoint has settings, so that the program may go on from a place where the debugger pauses it.
    fn has_settings(&self) -> bool {
        self.breakpoints.values().flat_map(FileBreakpoints::all).any(|breakpoint| breakpoint.settings != BreakpointSettings::default())
    }

    /// Returns whether the session has to find out where the program stands when the debugger pauses it at a breakpoint, before it tells of the pause.
    fn can_go_on_by_itself(&self) -> bool {
        self.destination.is_some() || self.has_settings()
    }

    /// Returns whether the breakpoints at the place of the present pause are still to be looked at, or their messages to be made. Without breakpoints there is
    /// nothing to look at.
    fn has_yet_to_look_around(&self) -> bool {
        self.decision.is_some() || (self.should_look_around && !self.breakpoints.is_empty())
    }

    /// Takes that the debugger has paused the program. The session tells of it at once, unless the program may go on from there.
    fn take_stop(&mut self, stopped: DebuggerStop, step: &mut DebugSessionStep) {
        self.threads.extend(stopped.thread_id);
        self.standstill.end();
        self.left_pause = None;
        self.drop_decision(step);
        let is_undecided = match stopped.reason {
            PauseReason::Breakpoint => self.can_go_on_by_itself(),
            PauseReason::Step => self.step_goal.is_some_and(StepGoal::is_way_back),
            PauseReason::Exception | PauseReason::Requested | PauseReason::Entry | PauseReason::Unknown => false,
        };
        match stopped.thread_id.or_else(|| self.threads.first().copied()) {
            Some(thread_id) if is_undecided => self.find_place(stopped, thread_id, step),
            Some(_) | None => self.show_stop(stopped, true, step),
        }
    }

    /// Takes that the program is paused for the user, as `stopped` says. The breakpoints at that place are looked at once the debugger has listed the frames
    /// when `should_look_around` says so, which it does not when that was done.
    fn show_stop(&mut self, stopped: DebuggerStop, should_look_around: bool, step: &mut DebugSessionStep) {
        let DebuggerStop { reason, thread_id, text } = stopped;
        self.pause_count = self.pause_count.saturating_add(1);
        self.is_resuming = false;
        self.is_pause_wanted = false;
        self.last_pause_reason = Some(reason);
        self.state = DebugSessionState::Paused { reason, thread_id, text };
        step.events.push(DebugSessionEvent::StateChanged);
        self.leave_pause(step);
        self.forget_destination(step);
        self.elapsed_time = self.asked_to_run_at.take().map(|asked_at| asked_at.elapsed());
        self.should_look_around = should_look_around && matches!(reason, PauseReason::Breakpoint | PauseReason::Step);
        if !self.should_look_around {
            self.step_goal = None;
        }
        self.ask_for_frames_of_pause(thread_id, step);
        if reason == PauseReason::Exception {
            self.unhandled_exception = Some(UnhandledException::default());
            self.ask_for_exception(thread_id, step);
        }
    }

    /// Asks the debugger for the newest frames of `paused_thread`, the thread that it named for the present pause, or else of one that it told before. Without
    /// one the frames have the reason in their place (DEBUGRUN-056).
    fn ask_for_frames_of_pause(&mut self, paused_thread: Option<DebuggedThreadId>, step: &mut DebugSessionStep) {
        if let Some(listed_thread) = paused_thread.or_else(|| self.threads.first().copied()) {
            self.ask_for_frames(listed_thread, step);
        } else {
            self.pause_without_thread = Some(self.pause_count);
            self.frames = PausedFrames::Refused { reason: "The debugger did not say which thread paused.".to_owned() };
            step.events.push(DebugSessionEvent::FramesChanged);
        }
    }

    /// Asks the debugger for the exception at which `throwing_thread` has paused, or keeps why it is not known when the debugger named no thread
    /// (DEBUGRUN-125).
    fn ask_for_exception(&mut self, throwing_thread: Option<DebuggedThreadId>, step: &mut DebugSessionStep) {
        if let Some(thread_id) = throwing_thread {
            let purpose = AnswerPurpose::DescribingException { pause_count: self.pause_count };
            self.ask_about_pause(AdapterRequest::ExceptionInfo { thread_id }, purpose, step);
        } else {
            let cause = "The debugger did not say which thread paused, so the exception is not known.".to_owned();
            self.leave_exception_untold(self.pause_count, cause, step);
        }
    }

    /// Asks the debugger for the newest frames of `thread_id` in the present pause (DEBUGRUN-056).
    fn ask_for_frames(&mut self, thread_id: DebuggedThreadId, step: &mut DebugSessionStep) {
        let request = AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT };
        self.ask_about_pause(request, AnswerPurpose::ListingFrames { pause_count: self.pause_count }, step);
    }

    /// Keeps the pause of `stopped` to itself, so that the session counts as running, and asks the debugger where `thread_id` stands.
    fn find_place(&mut self, stopped: DebuggerStop, thread_id: DebuggedThreadId, step: &mut DebugSessionStep) {
        self.run_on(step);
        if self.state == DebugSessionState::Starting {
            self.state = DebugSessionState::Running;
            step.events.push(DebugSessionEvent::StateChanged);
        }
        let number = self.open_decision(stopped, true, DecisionStage::FindingPlace);
        let request = AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: self.needed_frame_count() };
        self.ask(request, AnswerPurpose::Deciding { decision: number }, step);
    }

    /// Begins to find out about the breakpoints where the program stands, and returns the number of that decision.
    fn open_decision(&mut self, stopped: DebuggerStop, is_hidden: bool, stage: DecisionStage) -> u64 {
        self.decision_count = self.decision_count.saturating_add(1);
        self.decision = Some(OpenDecision { number: self.decision_count, stopped, is_hidden, is_at_destination: false, call_count: None, stage });
        self.decision_count
    }

    /// Takes that nothing more is to be found out about the breakpoints where the program stood. What has taken effect by then has.
    fn drop_decision(&mut self, step: &mut DebugSessionStep) {
        if self.decision.take().is_some() {
            self.tell_changed(step);
        }
    }

    /// Returns how many of the newest frames the messages of the breakpoints need.
    fn needed_frame_count(&self) -> u32 {
        let actions = self.breakpoints.values().flat_map(FileBreakpoints::all).filter_map(|breakpoint| breakpoint.settings.action.as_ref());
        actions.map(|action| action.message.frame_count()).max().unwrap_or(1)
    }

    /// Takes `answer`, the debugger's answer for the decision `number` or the words with which it refused, unless that decision is over.
    fn take_decision_answer(&mut self, number: u64, answer: Result<AdapterResponse, String>, step: &mut DebugSessionStep) {
        let Some(mut open) = self.decision.take_if(|open| open.number == number) else { return };
        match &mut open.stage {
            DecisionStage::FindingPlace => self.take_place(open, answer, step),
            DecisionStage::Deciding(decision) => {
                decision.take_answer(answer, &mut self.progress);
                self.advance_decision(open, step);
            }
            DecisionStage::CountingCalls => {
                open.call_count = answer.as_ref().ok().and_then(call_count_of);
                self.follow_goal(open, false, step);
            }
            DecisionStage::GoingOn => match answer {
                Ok(_) => self.begin_look_for_standstill(step),
                Err(message) => {
                    self.show_stop(open.stopped, false, step);
                    step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not run on: {message}") });
                }
            },
        }
    }

    /// Takes the frames in `answer`, which say where the program stands, and goes through the breakpoints there.
    fn take_place(&mut self, mut open: OpenDecision, answer: Result<AdapterResponse, String>, step: &mut DebugSessionStep) {
        let Ok(AdapterResponse::Frames { frames, total_count }) = answer else {
            self.show_stop(open.stopped, true, step);
            return;
        };
        open.call_count = total_count;
        // A step that only leads back ends in the middle of a statement, where no breakpoint is hit.
        if open.stopped.reason == PauseReason::Step {
            self.follow_goal(open, false, step);
            return;
        }
        open.is_at_destination = self.is_at_destination(frames.first());
        // On the way to a place that is forced no breakpoint does anything, but the pause before it, at which the user still is, counts its own.
        let there = if self.is_forced() { None } else { self.breakpoints_at(frames.first()) };
        let Some((breakpoints, told_condition)) = there else {
            if open.is_at_destination {
                open.stopped.reason = PauseReason::Step;
            }
            self.show_stop(open.stopped, false, step);
            return;
        };
        let place = StopPlace { told_condition, ..self.place_of(open.stopped.thread_id, frames) };
        open.stage = DecisionStage::Deciding(Box::new(BreakpointDecision::new(breakpoints, place)));
        self.advance_decision(open, step);
    }

    /// Goes through the breakpoints where the program is paused for the user. That changes nothing of the pause: they count the hit, write their messages, and
    /// set those free that wait for them.
    fn look_around(&mut self, step: &mut DebugSessionStep) {
        let goal = self.step_goal.take();
        let DebugSessionState::Paused { reason, thread_id, text } = &self.state else { return };
        let PausedFrames::Listed { frames, total_count } = &self.frames else { return };
        if *reason == PauseReason::Step && goal.is_some_and(|goal| !goal.does_end_at_statement(*total_count)) {
            return;
        }
        let stopped = DebuggerStop { reason: *reason, thread_id: *thread_id, text: text.clone() };
        let count = usize::try_from(self.needed_frame_count()).unwrap_or(usize::MAX);
        let place = self.place_of(stopped.thread_id, frames.iter().take(count).cloned().collect());
        // What the debugger has evaluated itself is not known here: a step may have ended before it did.
        let Some((breakpoints, _)) = self.breakpoints_at(place.frames.first()) else { return };
        self.open_decision(stopped, false, DecisionStage::Deciding(Box::new(BreakpointDecision::new(breakpoints, place))));
        if let Some(open) = self.decision.take() {
            self.advance_decision(open, step);
        }
    }

    /// Returns whether `frame` is at the place that the program is to run to.
    fn is_at_destination(&self, frame: Option<&CallFrame>) -> bool {
        let place = frame.and_then(|frame| frame.source.as_ref().map(|source| (&source.path, frame.line)));
        place.is_some_and(|(path, line)| self.breakpoints.values().any(|file| file.is_destination(path, line)))
    }

    /// Returns the breakpoints that can be hit where `frame` is, with what the debugger has said of the expression of the only one, or `None` when there is
    /// none at all, not even one that waits or is to be switched off.
    fn breakpoints_at(&mut self, frame: Option<&CallFrame>) -> Option<(Vec<LineBreakpoint>, ToldCondition)> {
        let frame = frame?;
        let path = &frame.source.as_ref()?.path;
        let there: Vec<(&FileBreakpoints, &LineBreakpoint)> =
            self.breakpoints.values().flat_map(|file| file.at(path, frame.line).map(move |breakpoint| (file, breakpoint))).collect();
        if there.is_empty() {
            return None;
        }
        let is_free = |id: BreakpointId| self.progress.get(&id).is_some_and(|awaited| awaited.has_taken_effect);
        let can_be_hit = |breakpoint: &LineBreakpoint| !self.is_spent(breakpoint.id) && breakpoint.settings.waits_for.is_none_or(is_free);
        let hittable: Vec<_> = there.into_iter().filter(|(_, breakpoint)| can_be_hit(breakpoint)).collect();
        let told_condition = if let [(file, breakpoint)] = hittable.as_slice() { file.told_condition(breakpoint, &mut self.condition_failures) } else { None };
        Some((hittable.into_iter().map(|(_, breakpoint)| breakpoint.clone()).collect(), told_condition))
    }

    /// Returns the place where `thread_id` stands with `frames` as the newest of its call stack.
    fn place_of(&self, thread_id: Option<DebuggedThreadId>, frames: Vec<CallFrame>) -> StopPlace {
        StopPlace { thread_id, frames, process_name: self.process_name.clone(), process_id: self.process_id, told_condition: None }
    }

    /// Goes on with `open` as far as possible without the debugger, and asks it for what is needed next.
    fn advance_decision(&mut self, mut open: OpenDecision, step: &mut DebugSessionStep) {
        let DecisionStage::Deciding(decision) = &mut open.stage else { return };
        let need = decision.advance(&mut self.progress);
        let frame_id = decision.frame().map(|frame| frame.id);
        let request = match (need, frame_id) {
            // Whoever wants the program to pause does not wait for more than the expression that was being evaluated.
            (DecisionNeed::Value(_) | DecisionNeed::Threads, _) if self.is_pause_wanted => None,
            (DecisionNeed::Value(expression), Some(frame_id)) => Some(AdapterRequest::evaluate(expression, frame_id)),
            (DecisionNeed::Threads, _) => Some(AdapterRequest::Threads),
            (DecisionNeed::Value(_), None) | (DecisionNeed::Nothing, _) => None,
        };
        let Some(request) = request else {
            self.finish_decision(open, step);
            return;
        };
        let purpose = AnswerPurpose::Deciding { decision: open.number };
        if open.is_hidden {
            self.ask(request, purpose, step);
        } else {
            self.ask_about_pause(request, purpose, step);
        }
        self.decision = Some(open);
    }

    /// Takes what has come of `finished`: tells it, and pauses the program for the user or lets it go on when the user knows of no pause yet.
    fn finish_decision(&mut self, finished: OpenDecision, step: &mut DebugSessionStep) {
        let OpenDecision { number, mut stopped, is_hidden, is_at_destination, call_count, stage } = finished;
        let DecisionStage::Deciding(decision) = stage else { return };
        let outcome = decision.into_outcome();
        step.events.extend(outcome.messages.into_iter().map(|text| DebugSessionEvent::BreakpointMessage { text }));
        step.events.extend(outcome.failure.map(|(part, reason)| DebugSessionEvent::BreakpointFailed { part, reason }));
        if outcome.has_hits {
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        }
        self.tell_changed(step);
        if !is_hidden {
            self.ask_for_held_run(step);
            return;
        }
        if outcome.should_pause || is_at_destination || self.is_pause_wanted {
            if !outcome.should_pause {
                stopped.reason = if is_at_destination { PauseReason::Step } else { PauseReason::Requested };
            }
            self.show_stop(stopped, false, step);
            return;
        }
        let mut open = OpenDecision { number, stopped, is_hidden, is_at_destination, call_count, stage: DecisionStage::GoingOn };
        match self.step_goal {
            Some(goal) if Some(goal.thread_id()) == open.stopped.thread_id => self.follow_goal(open, true, step),
            Some(goal) => {
                open.stage = DecisionStage::CountingCalls;
                let request = AdapterRequest::StackTrace { thread_id: goal.thread_id(), first_frame: 0, frame_limit: 1 };
                self.ask(request, AnswerPurpose::Deciding { decision: number }, step);
                self.decision = Some(open);
            }
            None => match open.stopped.thread_id.or_else(|| self.threads.first().copied()) {
                Some(thread_id) => self.go_on(open, AdapterRequest::Resume { thread_id }, step),
                None => self.show_stop(open.stopped, false, step),
            },
        }
    }

    /// Takes the step that the user has asked for to its end, from where its thread stands now, which is at the start of a statement or not.
    fn follow_goal(&mut self, mut open: OpenDecision, is_at_statement: bool, step: &mut DebugSessionStep) {
        let Some(goal) = &mut self.step_goal else {
            self.show_stop(open.stopped, false, step);
            return;
        };
        match goal.course_from(open.call_count, is_at_statement) {
            StepCourse::Ended => {
                open.stopped.reason = PauseReason::Step;
                open.stopped.thread_id = Some(goal.thread_id());
                self.show_stop(open.stopped, false, step);
            }
            StepCourse::Take { kind, is_way_back } => {
                goal.set_way_back(is_way_back);
                let request = step_request(kind, goal.thread_id());
                self.go_on(open, request, step);
            }
            StepCourse::Lost => self.show_stop(open.stopped, false, step),
        }
    }

    /// Lets the program go on as `request` asks, unless the user wants it to pause.
    fn go_on(&mut self, mut open: OpenDecision, request: AdapterRequest, step: &mut DebugSessionStep) {
        if self.is_pause_wanted {
            open.stopped.reason = PauseReason::Requested;
            self.show_stop(open.stopped, false, step);
            return;
        }
        self.ask(request, AnswerPurpose::Deciding { decision: open.number }, step);
        open.stage = DecisionStage::GoingOn;
        self.decision = Some(open);
    }
}

impl fmt::Debug for DebugSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DebugSession")
            .field("state", &self.state)
            .field("process_id", &self.process_id)
            .field("pause_count", &self.pause_count)
            .finish_non_exhaustive()
    }
}

/// Returns whether `event` shows that the program does something (DEBUGRUN-130). What the debugger says of a command, and of breakpoints that it was told,
/// comes also when the program stands still.
const fn is_sign_of_life(event: &DebugAdapterEvent) -> bool {
    match event {
        DebugAdapterEvent::Initialized
        | DebugAdapterEvent::Resumed { .. }
        | DebugAdapterEvent::BreakpointChanged { .. }
        | DebugAdapterEvent::BreakpointRemoved { .. } => false,
        DebugAdapterEvent::MessageLeftOut { event, .. } | DebugAdapterEvent::DeepMessageLeftOut { event } => !matches!(event, LeftOutEvent::Resumed),
        DebugAdapterEvent::ProcessStarted { .. }
        | DebugAdapterEvent::Paused { .. }
        | DebugAdapterEvent::ThreadStarted { .. }
        | DebugAdapterEvent::ThreadExited { .. }
        | DebugAdapterEvent::ModuleLoaded { .. }
        | DebugAdapterEvent::ModuleUnloaded { .. }
        | DebugAdapterEvent::Output { .. }
        | DebugAdapterEvent::Exited { .. }
        | DebugAdapterEvent::Terminated
        | DebugAdapterEvent::AdapterStopped { .. } => true,
    }
}

/// Whether the debugger holds the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProgramHold {
    /// It does, or has never had it.
    Kept,
    /// It was asked to let go of it (DEBUGRUN-161).
    BeingReleased,
}

/// How far handing the program to the debugger has come. The debugger says that it is ready to be told what to set before the program starts, and it
/// answers that it has taken the program, in either order; the program starts once the debugger was told after both that nothing more is to be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handover {
    /// The debugger has neither said that it is ready nor taken the program.
    Begun,
    /// The debugger has said that it is ready, and has not taken the program yet.
    Ready,
    /// The debugger has taken the program, and has not said yet that it is ready.
    Taken,
    /// Both, and the debugger was told that nothing more is to be set.
    Done,
}

impl Handover {
    /// Returns how far it has come once the debugger has said that it is ready.
    const fn when_ready(self) -> Self {
        match self {
            Self::Begun | Self::Ready => Self::Ready,
            Self::Taken | Self::Done => Self::Done,
        }
    }

    /// Returns how far it has come once the debugger has taken the program.
    const fn when_taken(self) -> Self {
        match self {
            Self::Begun | Self::Taken => Self::Taken,
            Self::Ready | Self::Done => Self::Done,
        }
    }
}

/// What the debugger has said of the expression of a breakpoint that it evaluates itself: that it holds, or why it could not be evaluated.
type ToldCondition = Option<Result<(), String>>;

/// Returns the frames that `response` lists, or that the debugger listed none, also when its list is empty (DEBUGRUN-056). A path that is too long to be one is
/// not known (DEBUGRUN-110).
fn listed_frames(response: AdapterResponse) -> PausedFrames {
    if let AdapterResponse::Frames { mut frames, total_count } = response {
        if frames.is_empty() {
            return PausedFrames::Refused { reason: "The debugger listed no calls for the paused thread.".to_owned() };
        }
        // The newest frames come first, so of a debugger that lists more than it was asked for the newest are kept (DEBUGRUN-056).
        frames.truncate(usize::try_from(LISTED_FRAME_LIMIT).unwrap_or(usize::MAX));
        let sources = frames.iter_mut().filter_map(|frame| frame.source.as_mut());
        for source in sources.filter(|source| source.path.chars().nth(LONGEST_SOURCE_PATH).is_some()) {
            // The name is the end of the path, so it says no more than that.
            *source = SourceFile { name: String::new(), path: String::new() };
        }
        PausedFrames::Listed { frames, total_count }
    } else {
        PausedFrames::Refused { reason: "The debugger did not list the frames.".to_owned() }
    }
}

/// Returns the request for a step of `kind` that `thread_id` takes.
const fn step_request(kind: DebugStepKind, thread_id: DebuggedThreadId) -> AdapterRequest {
    match kind {
        DebugStepKind::Into => AdapterRequest::StepInto { thread_id },
        DebugStepKind::Over => AdapterRequest::StepOver { thread_id },
        DebugStepKind::Out => AdapterRequest::StepOut { thread_id },
    }
}

/// Returns how many calls are on the call stack that `response` lists, when the debugger tells it.
const fn call_count_of(response: &AdapterResponse) -> Option<u64> {
    if let AdapterResponse::Frames { total_count, .. } = response { *total_count } else { None }
}

#[cfg(test)]
#[path = "../tests/unit/debug_session.rs"]
mod tests;
