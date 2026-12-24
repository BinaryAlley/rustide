//! The [`DebugSession`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, mem,
    time::{Duration, Instant},
};

use async_channel::Receiver;
use rustide_debug_adapter::{
    AdapterBreakpointId, AdapterRequest, AdapterResponse, BreakpointLine, BreakpointStatus, CallFrameId, DebugAdapterClient, DebugAdapterError,
    DebugAdapterEvent, DebuggedThreadId, ExceptionBreaks, LaunchRequest, OutputCategory, PauseReason, SourceFile, ThrownException, VariableSetId,
};

use crate::{
    BreakpointBinding, DebugSessionEnd, DebugSessionError, DebugSessionEvent, DebugSessionState, DebugSessionStep, DebugStepKind, PausedFrames,
    PendingDebugAnswer, SessionBreakpoint, UnhandledException,
    debugger_words::in_one_line,
    pause_watch::PauseWatch,
    pending_debug_answer::{AnswerPurpose, DebugAnswer},
    unfinished_output::UnfinishedOutput,
};

/// How many of the newest frames of the thread that paused a session asks the debugger for, and the most that it keeps of what the debugger lists
/// (DEBUGRUN-056).
pub const LISTED_FRAME_LIMIT: u32 = 1_000;

/// How long text without a line end is held back for the rest of its line before it is shown as it is (DEBUGRUN-006).
pub const HELD_OUTPUT_PATIENCE: Duration = Duration::from_millis(100);

/// One debugging session: a program under the debugger, from the moment it is handed to the debugger until the session has ended (DEBUGRUN-001).
///
/// The session never waits, so it can live on the user interface thread. Whoever owns it brings it what happens: each event of [`Self::adapter_events`]
/// through [`Self::handle_event`], and the answer to each request the session sent, which a [`DebugSessionStep`] hands out as a pending answer, through
/// [`Self::handle_answer`]. An answer and an event may come in either order; the events come in the order the debugger sent them. Text that the program writes
/// without a line end is held: whoever owns the session keeps the time for it, as [`DebugSessionStep::held_output`] says.
///
/// The session says that the program runs or is paused only once the debugger has said so (AGENTS.md rule 30). When it ends, however it ends, the debugger
/// is ended with it, and the program if it still runs (DEBUGRUN-022, DEBUGRUN-026).
pub struct DebugSession {
    /// The debugger of this session.
    client: DebugAdapterClient,
    /// The program to hand to the debugger, until that was done.
    launch: Option<LaunchRequest>,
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
    /// How often the program has paused.
    pause_count: u64,
    /// Tells the answers that were asked for about the present pause when it is over (DEBUGRUN-027).
    pause_watch: PauseWatch,
    /// What is known of the frames of the thread that paused.
    frames: PausedFrames,
    /// The exception that the program paused at, once the debugger has told of it.
    exception: Option<Box<ThrownException>>,
    /// The last exception that the program paused at and nothing handles, as far as the debugger told, also once the program has run on.
    unhandled_exception: Option<UnhandledException>,
    /// The breakpoints of each source file that has any, by the file's path.
    breakpoints: BTreeMap<String, FileBreakpoints>,
    /// How often breakpoints of a source file were set in this session.
    breakpoint_revision: u64,
    /// How many answers to breakpoints the debugger still owes.
    awaited_breakpoint_answers: u32,
    /// What the debugger said about breakpoints that it has not named in an answer yet, while it owes such answers: an event may overtake the answer
    /// that tells the identifier it speaks of.
    early_bindings: Vec<(AdapterBreakpointId, BreakpointBinding)>,
    /// The exceptions that the program is to pause at, once they were chosen (DEBUGRUN-065).
    exception_breaks: Option<ExceptionBreaks>,
    /// The exit code of the program, once the debugger told it.
    exit_code: Option<i64>,
    /// Whether the debugger was asked to let the program run on or take a step, and has neither answered nor said that the program runs.
    is_resuming: bool,
    /// When the debugger was asked to let the program run on or take a step, until the program has paused again or the debugger has refused.
    asked_to_run_at: Option<Instant>,
    /// How long the program took from there to the pause that it is in.
    elapsed_time: Option<Duration>,
    /// What the program has written since its last line end, until it is handed on.
    unfinished_output: UnfinishedOutput,
}

impl DebugSession {
    /// Starts a session that debugs the program of `launch` with the debugger of `client`, which must not have been used before. The returned step holds the
    /// first answer to wait for.
    pub fn start(client: DebugAdapterClient, launch: LaunchRequest) -> (Self, DebugSessionStep) {
        let session = Self {
            client,
            launch: Some(launch),
            state: DebugSessionState::Starting,
            handover: Handover::Begun,
            process_name: None,
            process_id: None,
            threads: BTreeSet::new(),
            pause_count: 0,
            pause_watch: PauseWatch::new(),
            frames: PausedFrames::Unknown,
            exception: None,
            unhandled_exception: None,
            breakpoints: BTreeMap::new(),
            breakpoint_revision: 0,
            awaited_breakpoint_answers: 0,
            early_bindings: Vec::new(),
            exception_breaks: None,
            exit_code: None,
            is_resuming: false,
            asked_to_run_at: None,
            elapsed_time: None,
            unfinished_output: UnfinishedOutput::default(),
        };
        let mut step = DebugSessionStep::default();
        session.ask(AdapterRequest::initialize(), AnswerPurpose::Opening, &mut step);
        (session, step)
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

    /// Returns the identifier of the program's process, once the debugger has told it.
    pub const fn process_id(&self) -> Option<u32> {
        self.process_id
    }

    /// Returns whether the debugger was asked to let the paused program run on or take a step, and has neither done nor refused it. When this ends with the
    /// program still in the same pause, the debugger has refused.
    pub const fn is_resuming(&self) -> bool {
        self.is_resuming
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
    /// the debugger has listed them.
    pub const fn frames(&self) -> &PausedFrames {
        &self.frames
    }

    /// Returns the exception that the program paused at (DEBUGRUN-060, DEBUGRUN-072): `None` while the program is not paused at one, and until the
    /// debugger has told of it.
    pub fn exception(&self) -> Option<&ThrownException> {
        self.exception.as_deref()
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
        self.breakpoints.values().map(|file| (&file.source, file.breakpoints.as_slice()))
    }

    /// Returns what is known of the breakpoints of the source file at `path`, in the order in which they were set; none when the file has none.
    pub fn breakpoints_of(&self, path: &str) -> &[SessionBreakpoint] {
        self.breakpoints.get(path).map_or(&[], |file| file.breakpoints.as_slice())
    }

    /// Sets the breakpoints of `source` to those on `lines`, counted from one. They take the place of the file's earlier ones (BREAKPOINT-004). The
    /// debugger is told at once, or as soon as it has taken the program, which is before the program starts. Until it has answered, nothing is known of
    /// whether they are bound (BREAKPOINT-013). Nothing happens once the session has ended.
    pub fn set_breakpoints(&mut self, source: SourceFile, lines: Vec<u32>) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        self.breakpoint_revision = self.breakpoint_revision.saturating_add(1);
        let breakpoints = lines.into_iter().map(|line| SessionBreakpoint { line, binding: BreakpointBinding::Unknown }).collect();
        let file = FileBreakpoints { source, revision: self.breakpoint_revision, breakpoints, ids: Vec::new() };
        if self.handover == Handover::Done {
            self.tell_breakpoints(&file, &mut step);
        }
        if file.breakpoints.is_empty() {
            self.breakpoints.remove(&file.source.path);
        } else {
            self.breakpoints.insert(file.source.path.clone(), file);
        }
        step.events.push(DebugSessionEvent::BreakpointsChanged);
        step
    }

    /// Makes the program pause at the exceptions of `breaks`, in place of those chosen earlier (DEBUGRUN-065, DEBUGRUN-067). The debugger is told at once,
    /// while the program runs as well as while it is paused, or as soon as it has taken the program, which is before the program starts. One that is never
    /// told pauses only at exceptions that nothing handles. When it refuses, the session says so as [`DebugSessionEvent::CommandRefused`]. Nothing happens
    /// once the session has ended.
    pub fn set_exception_breaks(&mut self, breaks: ExceptionBreaks) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
        }
        self.exception_breaks = Some(breaks);
        if self.handover == Handover::Done {
            self.tell_exception_breaks(&mut step);
        }
        step
    }

    /// Asks the debugger for the scopes of the frame `frame_id` of the paused program (VARIABLES-010). Its answer comes as
    /// [`DebugSessionEvent::ScopesListed`], unless the program has run on by then.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused: the debugger's names for frames hold only while it is.
    pub fn list_scopes(&self, frame_id: CallFrameId) -> Result<DebugSessionStep, DebugSessionError> {
        self.ask_while_paused(AdapterRequest::Scopes { frame_id }, AnswerPurpose::ListingScopes { pause_count: self.pause_count, frame_id })
    }

    /// Asks the debugger for variables of `set`: those of a scope, or the members of a value (VARIABLES-004). The first `first` are left out, and at
    /// most `count` are listed, or all for zero (VARIABLES-051). Its answer comes as [`DebugSessionEvent::VariablesListed`], unless the program has
    /// run on by then.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused: the debugger's names for sets hold only while it is.
    pub fn list_variables(&self, set: VariableSetId, first: u32, count: u32) -> Result<DebugSessionStep, DebugSessionError> {
        let purpose = AnswerPurpose::ListingVariables { pause_count: self.pause_count, set, first };
        self.ask_while_paused(AdapterRequest::Variables { set, first, count }, purpose)
    }

    /// Takes `event`, which the debugger reported, and returns what follows from it. Nothing follows once the session has ended. What the debugger reports of a
    /// program before it was handed one is forgotten when the session begins ([`Self::has_begun`]).
    pub fn handle_event(&mut self, event: DebugAdapterEvent) -> DebugSessionStep {
        let mut step = DebugSessionStep::default();
        if self.has_ended() {
            return step;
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
                self.threads.extend(thread_id);
                self.pause_count = self.pause_count.saturating_add(1);
                self.is_resuming = false;
                self.state = DebugSessionState::Paused { reason, thread_id, text };
                step.events.push(DebugSessionEvent::StateChanged);
                self.leave_pause(&mut step);
                self.elapsed_time = self.asked_to_run_at.take().map(|asked_at| asked_at.elapsed());
                if let Some(listed_thread) = thread_id.or_else(|| self.threads.first().copied()) {
                    let request = AdapterRequest::StackTrace { thread_id: listed_thread, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT };
                    self.ask_about_pause(request, AnswerPurpose::ListingFrames { pause_count: self.pause_count }, &mut step);
                }
                if reason == PauseReason::Exception {
                    self.unhandled_exception = Some(UnhandledException::default());
                }
                if let (PauseReason::Exception, Some(throwing_thread)) = (reason, thread_id) {
                    let purpose = AnswerPurpose::DescribingException { pause_count: self.pause_count };
                    self.ask_about_pause(AdapterRequest::ExceptionInfo { thread_id: throwing_thread }, purpose, &mut step);
                }
            }
            DebugAdapterEvent::Resumed { .. } => self.run_on(&mut step),
            DebugAdapterEvent::ThreadStarted { thread_id } => {
                self.threads.insert(thread_id);
            }
            DebugAdapterEvent::ThreadExited { thread_id } => {
                self.threads.remove(&thread_id);
                step.events.push(DebugSessionEvent::ThreadEnded { thread_id });
            }
            DebugAdapterEvent::ModuleLoaded { name, path, symbol_status } => {
                step.events.push(DebugSessionEvent::ModuleLoaded { name, path, symbol_status });
            }
            DebugAdapterEvent::ModuleUnloaded { .. } => {}
            DebugAdapterEvent::BreakpointChanged { status } => self.rebind(status.id, binding_of(status), &mut step),
            DebugAdapterEvent::BreakpointRemoved { status } => {
                self.rebind(status.id, BreakpointBinding::NotBound { reason: "The debugger dropped the breakpoint.".to_owned() }, &mut step);
            }
            DebugAdapterEvent::Output { category, text } => self.take_output(category, &text, &mut step),
            DebugAdapterEvent::Exited { exit_code } => self.exit_code = Some(exit_code),
            DebugAdapterEvent::Terminated => self.end(self.exited(), &mut step),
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
        match result {
            Ok(response) => self.take_response(purpose, response, &mut step),
            Err(DebugAdapterError::RequestRefused { message, .. }) => self.take_refusal(purpose, &message, &mut step),
            // The session wanted the answer no longer, so nothing follows from its absence (DEBUGRUN-027).
            Err(DebugAdapterError::RequestCancelled) => {}
            // The reason is the one that the event of the debugger's end gives, whichever of the two comes first.
            Err(DebugAdapterError::AdapterStopped { reason }) => self.fail(&reason, &mut step),
            Err(
                error @ (DebugAdapterError::StartFailed { .. }
                | DebugAdapterError::MalformedHeader { .. }
                | DebugAdapterError::MessageTooLarge { .. }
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

    /// Asks the debugger to let the paused program run on (DEBUGRUN-075). The session stays paused until the debugger says that the program runs.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused, [`DebugSessionError::AlreadyResuming`] when the debugger was asked already
    /// and has not answered, and [`DebugSessionError::NoThreadKnown`] when the debugger never told a thread of the program. Nothing changes then.
    pub fn resume(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        let thread_id = self.thread_to_run_by()?;
        let mut step = DebugSessionStep::default();
        self.ask(AdapterRequest::Resume { thread_id }, AnswerPurpose::Resuming { pause_count: self.pause_count }, &mut step);
        self.is_resuming = true;
        self.asked_to_run_at = Some(Instant::now());
        Ok(step)
    }

    /// Asks the debugger to let the paused program take a step of `kind` (DEBUGRUN-030, DEBUGRUN-075). The session stays paused until the debugger says
    /// that the program runs, and is paused again once the debugger says that the step has ended, or that something else paused the program before.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::resume`] returns in the same cases. Nothing changes then.
    pub fn step(&mut self, kind: DebugStepKind) -> Result<DebugSessionStep, DebugSessionError> {
        let thread_id = self.thread_to_run_by()?;
        let request = match kind {
            DebugStepKind::Into => AdapterRequest::StepInto { thread_id },
            DebugStepKind::Over => AdapterRequest::StepOver { thread_id },
            DebugStepKind::Out => AdapterRequest::StepOut { thread_id },
        };
        let mut step = DebugSessionStep::default();
        self.ask(request, AnswerPurpose::Stepping { pause_count: self.pause_count }, &mut step);
        self.is_resuming = true;
        self.asked_to_run_at = Some(Instant::now());
        Ok(step)
    }

    /// Asks the debugger to pause the running program (DEBUGRUN-024). The session keeps running until the debugger says that the program has paused.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotRunning`] when the program does not run. Nothing changes then.
    pub fn pause(&mut self) -> Result<DebugSessionStep, DebugSessionError> {
        if self.state != DebugSessionState::Running {
            return Err(DebugSessionError::NotRunning { state: self.state.clone() });
        }
        let mut step = DebugSessionStep::default();
        match self.threads.first() {
            Some(thread_id) => self.ask(AdapterRequest::Pause { thread_id: *thread_id }, AnswerPurpose::Pausing, &mut step),
            None => self.ask(AdapterRequest::Threads, AnswerPurpose::FindingThreadToPause, &mut step),
        }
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

    /// Returns the thread by which the paused program is let run: the one that paused, or one that the debugger told before.
    ///
    /// # Errors
    ///
    /// Returns why the program cannot be let run now.
    fn thread_to_run_by(&self) -> Result<DebuggedThreadId, DebugSessionError> {
        let DebugSessionState::Paused { thread_id: paused_thread, .. } = &self.state else {
            return Err(DebugSessionError::NotPaused { state: self.state.clone() });
        };
        if self.is_resuming {
            return Err(DebugSessionError::AlreadyResuming);
        }
        paused_thread.or_else(|| self.threads.first().copied()).ok_or(DebugSessionError::NoThreadKnown)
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

    /// Sends `request`, which asks about the pause that the program is in, to the debugger when the program is paused, and returns the step that waits for
    /// its answer, which is for `purpose`.
    ///
    /// # Errors
    ///
    /// Returns [`DebugSessionError::NotPaused`] when the program is not paused.
    fn ask_while_paused(&self, request: AdapterRequest, purpose: AnswerPurpose) -> Result<DebugSessionStep, DebugSessionError> {
        if !matches!(self.state, DebugSessionState::Paused { .. }) {
            return Err(DebugSessionError::NotPaused { state: self.state.clone() });
        }
        let mut step = DebugSessionStep::default();
        self.ask_about_pause(request, purpose, &mut step);
        Ok(step)
    }

    /// Returns whether an answer that was asked for when the program had paused `pause_count` times speaks of the program as it stands.
    fn is_of_this_pause(&self, pause_count: u64) -> bool {
        pause_count == self.pause_count && matches!(self.state, DebugSessionState::Paused { .. })
    }

    /// Tells the debugger the breakpoints of `file`.
    fn tell_breakpoints(&mut self, file: &FileBreakpoints, step: &mut DebugSessionStep) {
        let breakpoints = file.breakpoints.iter().map(|breakpoint| BreakpointLine { line: breakpoint.line, condition: None }).collect();
        let request = AdapterRequest::SetBreakpoints { source: file.source.clone(), breakpoints };
        self.awaited_breakpoint_answers = self.awaited_breakpoint_answers.saturating_add(1);
        self.ask(request, AnswerPurpose::SettingBreakpoints { revision: file.revision }, step);
    }

    /// Tells the debugger the exceptions that the program is to pause at, once they were chosen.
    fn tell_exception_breaks(&self, step: &mut DebugSessionStep) {
        if let Some(breaks) = &self.exception_breaks {
            self.ask(AdapterRequest::set_exception_breakpoints(breaks), AnswerPurpose::SettingExceptionBreaks, step);
        }
    }

    /// Takes that the debugger has answered, one way or the other, to breakpoints that it was told as `revision`, and returns the file they are of,
    /// unless its breakpoints were set again since. What the debugger said early holds only as long as it owes such an answer.
    fn answered_breakpoints(&mut self, revision: u64) -> Option<&mut FileBreakpoints> {
        self.awaited_breakpoint_answers = self.awaited_breakpoint_answers.saturating_sub(1);
        self.breakpoints.values_mut().find(|file| file.revision == revision)
    }

    /// Keeps what the debugger says in `statuses` about the breakpoints that it was told as `revision`. When it does not answer for each of them, none
    /// counts as bound (AGENTS.md rule 30).
    fn take_breakpoint_statuses(&mut self, revision: u64, statuses: Vec<BreakpointStatus>, step: &mut DebugSessionStep) {
        let mut early_bindings = mem::take(&mut self.early_bindings);
        if let Some(file) = self.answered_breakpoints(revision) {
            if statuses.len() == file.breakpoints.len() {
                file.ids = statuses.iter().map(|status| status.id).collect();
                for (breakpoint, status) in file.breakpoints.iter_mut().zip(statuses) {
                    let early = early_bindings.iter().position(|(id, _)| *id == status.id).map(|index| early_bindings.swap_remove(index).1);
                    breakpoint.binding = early.unwrap_or_else(|| binding_of(status));
                }
            } else {
                file.mark_not_bound(&format!("The debugger answered for {} of {} breakpoints.", statuses.len(), file.breakpoints.len()));
            }
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        }
        if self.awaited_breakpoint_answers > 0 {
            self.early_bindings = early_bindings;
        }
    }

    /// Keeps `binding` as what the debugger says now about the breakpoint that it knows as `id`. While the debugger owes an answer to breakpoints, the
    /// identifier may be one that this answer is about to tell, so it is kept for then.
    fn rebind(&mut self, id: AdapterBreakpointId, binding: BreakpointBinding, step: &mut DebugSessionStep) {
        let known = self.breakpoints.values_mut().find_map(|file| {
            let index = file.ids.iter().position(|known| *known == id)?;
            file.breakpoints.get_mut(index)
        });
        if let Some(breakpoint) = known {
            breakpoint.binding = binding;
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        } else if self.awaited_breakpoint_answers > 0 {
            self.early_bindings.retain(|(early, _)| *early != id);
            self.early_bindings.push((id, binding));
        }
    }

    /// Takes that handing the program over has come to `next`, and tells the debugger that nothing more is to be set, which lets the program start, when
    /// it has come there just now.
    fn hand_over(&mut self, next: Handover, step: &mut DebugSessionStep) {
        let is_newly_done = next == Handover::Done && self.handover != Handover::Done;
        self.handover = next;
        if is_newly_done {
            let files = mem::take(&mut self.breakpoints);
            for file in files.values() {
                self.tell_breakpoints(file, step);
            }
            self.breakpoints = files;
            self.tell_exception_breaks(step);
            self.ask(AdapterRequest::ConfigurationDone, AnswerPurpose::Configuring, step);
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
            // The debugger lets the program go when it answers this, and some tell nothing of the program's process (DEBUGRUN-076).
            AnswerPurpose::Configuring => {
                if self.state == DebugSessionState::Starting {
                    self.state = DebugSessionState::Running;
                    step.events.push(DebugSessionEvent::StateChanged);
                }
            }
            AnswerPurpose::Pausing | AnswerPurpose::SettingExceptionBreaks => {}
            AnswerPurpose::Resuming { pause_count } | AnswerPurpose::Stepping { pause_count } => {
                if pause_count == self.pause_count {
                    self.run_on(step);
                }
            }
            AnswerPurpose::FindingThreadToPause => self.pause_one_of(response, step),
            AnswerPurpose::ListingFrames { pause_count } => {
                let frames = if let AdapterResponse::Frames { mut frames, total_count } = response {
                    // The newest frames come first, so of a debugger that lists more than it was asked for the newest are kept (DEBUGRUN-056).
                    frames.truncate(usize::try_from(LISTED_FRAME_LIMIT).unwrap_or(usize::MAX));
                    PausedFrames::Listed { frames, total_count }
                } else {
                    PausedFrames::Refused { reason: "The debugger did not list the frames.".to_owned() }
                };
                self.take_frames(pause_count, frames, step);
            }
            AnswerPurpose::DescribingException { pause_count } => {
                if self.is_of_this_pause(pause_count)
                    && let AdapterResponse::Exception(thrown) = response
                {
                    self.unhandled_exception = UnhandledException::of(&thrown);
                    self.exception = Some(thrown);
                    step.events.push(DebugSessionEvent::ExceptionChanged);
                }
            }
            AnswerPurpose::ListingScopes { pause_count, frame_id } => {
                if self.is_of_this_pause(pause_count) {
                    let scopes =
                        if let AdapterResponse::Scopes(scopes) = response { Ok(scopes) } else { Err("The debugger did not list the scopes.".to_owned()) };
                    step.events.push(DebugSessionEvent::ScopesListed { frame_id, scopes });
                }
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
        }
    }

    /// Keeps `frames` as what is known of the frames, when they are of the pause that the program is in: `pause_count` says after which pause they were
    /// asked for.
    fn take_frames(&mut self, pause_count: u64, frames: PausedFrames, step: &mut DebugSessionStep) {
        if self.is_of_this_pause(pause_count) {
            self.frames = frames;
            step.events.push(DebugSessionEvent::FramesChanged);
        }
    }

    /// Takes that the pause which the program was in is over while the session goes on: what was asked about that pause is wanted no longer
    /// (DEBUGRUN-027), and what was known of it is forgotten. A session that ends does not come here: its debugger ends with it, so nothing is cancelled.
    fn leave_pause(&mut self, step: &mut DebugSessionStep) {
        mem::replace(&mut self.pause_watch, PauseWatch::new()).end();
        self.forget_pause(step);
    }

    /// Hands the program to the debugger, with which the session begins, unless that was done. Everything that the debugger has told of a program so far is
    /// forgotten, because it cannot know anything of this one yet (DEBUGRUN-076).
    fn begin(&mut self, step: &mut DebugSessionStep) {
        let Some(launch) = self.launch.take() else { return };
        self.leave_pause(step);
        self.state = DebugSessionState::Starting;
        self.process_name = None;
        self.process_id = None;
        self.threads.clear();
        self.pause_count = 0;
        self.exit_code = None;
        self.unhandled_exception = None;
        self.ask(AdapterRequest::Launch(launch), AnswerPurpose::Launching, step);
        step.events.push(DebugSessionEvent::StateChanged);
    }

    /// Forgets the time, the frames and the exception, which hold only while the program stands still, and says so for the last two when they were known.
    fn forget_pause(&mut self, step: &mut DebugSessionStep) {
        self.elapsed_time = None;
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

    /// Takes that the debugger refused what was asked for `purpose`, saying `message`. A program that the debugger does not take or start ends the session;
    /// a refused command leaves it as it was (DEBUGRUN-026, DEBUGRUN-075). The words are one short line wherever they are told (DEBUGRUN-083).
    fn take_refusal(&mut self, purpose: AnswerPurpose, message: &str, step: &mut DebugSessionStep) {
        let message = in_one_line(message);
        match purpose {
            AnswerPurpose::Opening | AnswerPurpose::Launching | AnswerPurpose::Configuring => {
                self.end_as_failed(format!("The debugger could not start the program: {message}"), step);
            }
            AnswerPurpose::Resuming { pause_count } => {
                if pause_count == self.pause_count {
                    self.is_resuming = false;
                    self.asked_to_run_at = None;
                }
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not run on: {message}") });
            }
            AnswerPurpose::Stepping { pause_count } => {
                if pause_count == self.pause_count {
                    self.is_resuming = false;
                    self.asked_to_run_at = None;
                }
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The step could not be taken: {message}") });
            }
            AnswerPurpose::Pausing | AnswerPurpose::FindingThreadToPause => {
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The program could not be paused: {message}") });
            }
            AnswerPurpose::ListingFrames { pause_count } => {
                let frames = PausedFrames::Refused { reason: format!("The debugger could not list the frames: {message}") };
                self.take_frames(pause_count, frames, step);
            }
            AnswerPurpose::DescribingException { .. } => {}
            AnswerPurpose::ListingScopes { pause_count, frame_id } => {
                if self.is_of_this_pause(pause_count) {
                    let scopes = Err(format!("The debugger could not list the scopes: {message}"));
                    step.events.push(DebugSessionEvent::ScopesListed { frame_id, scopes });
                }
            }
            AnswerPurpose::ListingVariables { pause_count, set, first } => {
                if self.is_of_this_pause(pause_count) {
                    let variables = Err(format!("The debugger could not list the variables: {message}"));
                    step.events.push(DebugSessionEvent::VariablesListed { set, first, variables });
                }
            }
            AnswerPurpose::SettingBreakpoints { revision } => {
                if let Some(file) = self.answered_breakpoints(revision) {
                    file.mark_not_bound(&format!("The debugger did not take the breakpoint: {message}"));
                    step.events.push(DebugSessionEvent::BreakpointsChanged);
                }
            }
            AnswerPurpose::SettingExceptionBreaks => {
                step.events.push(DebugSessionEvent::CommandRefused { reason: format!("The debugger did not take the exceptions to pause at: {message}") });
            }
        }
    }

    /// Takes `text`, which was written in `category`, and hands on the whole lines that the category has written by now, and an unfinished one that has
    /// become long (DEBUGRUN-006).
    fn take_output(&mut self, category: OutputCategory, text: &str, step: &mut DebugSessionStep) {
        step.events.extend(self.unfinished_output.take(category, text).map(|written| DebugSessionEvent::Output { category, text: written }));
        step.held_output = self.unfinished_output.is_held(category).then_some(category);
    }

    /// Ends the session because the debugger stopped, for `reason`, which can hold words of the debugger.
    fn fail(&mut self, reason: &str, step: &mut DebugSessionStep) {
        self.end_as_failed(in_one_line(reason), step);
    }

    /// Ends the session because the debugger stopped or refused the program, for `reason`, in which the words of the debugger are one short line
    /// (DEBUGRUN-083). When the program had ended by then, it ended by itself; when the debugger was never handed the program, it was not started.
    fn end_as_failed(&mut self, reason: String, step: &mut DebugSessionStep) {
        let end = match self.exit_code {
            _ if !self.has_begun() => DebugSessionEnd::DebuggerNotStarted { reason },
            Some(_) => self.exited(),
            None => DebugSessionEnd::DebuggerFailed { reason },
        };
        self.end(end, step);
    }

    /// Returns the end of a program that ended by itself. The pinned debugger tells the exit code 0 for a program that an unhandled exception ended, so a 0 is
    /// not passed on after one: it would make a crash look like a success (DEBUGRUN-063).
    fn exited(&self) -> DebugSessionEnd {
        let is_made_up = |code: &i64| *code == 0 && self.unhandled_exception.is_some();
        DebugSessionEnd::Exited { exit_code: self.exit_code.filter(|code| !is_made_up(code)) }
    }

    /// Ends the session as `end` says, unless it has ended: hands on what was left of the lines that were being written, and ends the debugger with
    /// everything it started.
    fn end(&mut self, end: DebugSessionEnd, step: &mut DebugSessionStep) {
        if self.has_ended() {
            return;
        }
        step.events.extend(self.unfinished_output.release_all().map(|(category, text)| DebugSessionEvent::Output { category, text }));
        self.client.stop();
        self.is_resuming = false;
        self.state = DebugSessionState::Ended(end);
        step.events.push(DebugSessionEvent::StateChanged);
        self.forget_pause(step);
        self.early_bindings.clear();
        if !self.breakpoints.is_empty() {
            self.breakpoints.clear();
            step.events.push(DebugSessionEvent::BreakpointsChanged);
        }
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

/// The breakpoints of one source file, as a session keeps them.
struct FileBreakpoints {
    /// The file.
    source: SourceFile,
    /// Which telling of breakpoints of the session these are. The debugger's answer to them carries it.
    revision: u64,
    /// The breakpoints, in the order in which they were set.
    breakpoints: Vec<SessionBreakpoint>,
    /// The debugger's identifier of each breakpoint, in the same order, once it has told them.
    ids: Vec<AdapterBreakpointId>,
}

impl FileBreakpoints {
    /// Takes that none of the breakpoints is bound, for `reason`.
    fn mark_not_bound(&mut self, reason: &str) {
        self.ids.clear();
        for breakpoint in &mut self.breakpoints {
            breakpoint.binding = BreakpointBinding::NotBound { reason: reason.to_owned() };
        }
    }
}

/// Returns what `status` says about whether its breakpoint is bound.
fn binding_of(status: BreakpointStatus) -> BreakpointBinding {
    if status.is_bound {
        BreakpointBinding::Bound { line: status.line }
    } else {
        BreakpointBinding::NotBound { reason: status.message.map_or_else(|| "The debugger gave no reason.".to_owned(), |words| in_one_line(&words)) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_session.rs"]
mod tests;
