//! The [`SessionFollower`] type.

use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Task};
use rustide_debug_adapter::{CallFrame, DebuggedThreadId, OutputCategory, PauseReason};
use rustide_platform::{can_be_file_in_shared_folder, can_be_local_file};
use rustide_process_diagnostics::{
    DiagnosticSource, ProcessDiagnostics, ProcessDiagnosticsError, ProcessDiagnosticsEvent, ProcessDiagnosticsEvents, SessionClock,
};
use rustide_user_interface::{DebugService, DebuggedProgramEvent, SettingsRegistry, SolutionService};
use rustide_workspace::{DebugStepKind, OutputEntry, OutputLineKind, OutputText, PausedFrames};

use crate::{
    diagnostic_tool::{DiagnosticTool, ENABLED_SETTING},
    diagnostic_tools::DiagnosticTools,
    output_lines::OutputLines,
    pause::{EventPlace, Pause, PauseKind, Resumption},
};

/// How often the window learns how long the program has run, also when nothing is measured.
const TICK: Duration = Duration::from_millis(250);

/// How long the program runs at most before its graphs say that the debugger has not told which process it is (DIAGTOOLS-141).
const NAMING_LIMIT: Duration = Duration::from_secs(10);

/// How long the runtime is listened to at most after the end of a session, for what happened before it (DIAGTOOLS-145).
const LISTENING_LIMIT: Duration = Duration::from_secs(1);

/// Why nothing is measured of a program whose process nobody knows (DIAGTOOLS-141).
const NO_PROCESS: &str = "The debugger did not tell which process the program is, so nothing can be measured.";

/// Starts to measure the process with a number, with the times of a clock.
type StartMeasuring = Box<dyn Fn(u32, &SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents)>;

/// How a debugged program is measured.
pub(crate) struct Measuring {
    /// Starts it.
    pub(crate) start: StartMeasuring,
    /// How long the program runs at most before it counts as one whose process is not known.
    pub(crate) naming_limit: Duration,
}

/// Lets Diagnostic Tools collect what happens to each debugged program: it listens to the debug service, measures the process that the debugger names, and
/// tells both to [`DiagnosticTools`] (DIAGTOOLS-140 to DIAGTOOLS-146).
#[derive(Debug)]
pub(crate) struct SessionFollower {
    /// What the window shows.
    tools: Entity<DiagnosticTools>,
    /// Where the tools report their problems (DIAGTOOLS-014).
    output: OutputText,
    /// How the program is measured.
    measuring: Measuring,
    /// The session that is collected.
    session: Option<FollowedSession>,
    /// The measuring of the session that has ended, whose runtime may still tell what happened before the end, and the task that gives it up in time
    /// (DIAGTOOLS-145).
    last_news: Option<(RunningMeasuring, Task<()>)>,
}

/// The measuring of a program, with the task that takes what it finds out. When it is dropped, both end.
type RunningMeasuring = (ProcessDiagnostics, Task<()>);

/// A debugging session that is collected. When it is dropped, everything that belongs to it ends.
#[derive(Debug, Default)]
struct FollowedSession {
    /// The time that the program runs, once it has begun to.
    clock: Option<SessionClock>,
    /// The number of its process, once the debugger has told it.
    process_id: Option<u32>,
    /// The measuring, once it has begun.
    measuring: Option<RunningMeasuring>,
    /// The task that tells how long the program has run, while it runs.
    ticking: Option<Task<()>>,
    /// Why the program has paused, while the debugger still has to tell where.
    awaited_place: Option<PauseReason>,
    /// The file of the last pause while it is not known where its path led then.
    awaited_destination: Option<PathBuf>,
    /// Whether the graphs say that the process is not known.
    is_unnamed_told: bool,
    /// The lines of the standard output.
    output_lines: OutputLines,
    /// The lines of the error output.
    error_lines: OutputLines,
}

impl fmt::Debug for Measuring {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Measuring").field("naming_limit", &self.naming_limit).finish_non_exhaustive()
    }
}

impl Default for Measuring {
    fn default() -> Self {
        Self { start: Box::new(ProcessDiagnostics::start), naming_limit: NAMING_LIMIT }
    }
}

impl FollowedSession {
    /// Returns how long the program has run.
    fn time(&self) -> Duration {
        self.clock.as_ref().map_or_default(SessionClock::session_time)
    }

    /// Returns the lines that have begun and that nothing will be added to for now.
    fn finish_lines(&mut self) -> Vec<String> {
        self.output_lines.finish().into_iter().chain(self.error_lines.finish()).collect()
    }
}

/// What the debugger tells.
impl SessionFollower {
    /// Lets `tools` collect every debugging session from now on, which is measured by `measuring`. The tools write their problems to `output`.
    pub(crate) fn follow(app: &mut App, tools: &Entity<DiagnosticTools>, output: OutputText, measuring: Measuring) {
        let service = DebugService::global(app);
        let follower = app.new(|_| Self { tools: tools.clone(), output, measuring, session: None, last_news: None });
        let placed = follower.clone();
        app.observe(&service, move |debugger, observer_app| placed.update(observer_app, |this, context| this.find_place(&debugger, context))).detach();
        let subscription = app.subscribe(&service, move |debugger, event: &DebuggedProgramEvent, event_app| {
            follower.update(event_app, |this, context| this.take(event, &debugger, context));
        });
        subscription.detach();
    }

    /// Follows `event`, which `service` has told.
    fn take(&mut self, event: &DebuggedProgramEvent, service: &Entity<DebugService>, context: &mut Context<'_, Self>) {
        match event {
            DebuggedProgramEvent::SessionBegan => self.begin(context),
            DebuggedProgramEvent::ProcessKnown { process_id } => {
                if let Some(session) = &mut self.session {
                    session.process_id = Some(*process_id);
                }
                self.measure(context);
            }
            DebuggedProgramEvent::Ran { step } => self.run(*step, context),
            DebuggedProgramEvent::Paused { reason, thread_id } => {
                self.pause(*reason, *thread_id, context);
                // The debugger can have told the place already.
                self.find_place(service, context);
            }
            DebuggedProgramEvent::Wrote { category, text } => self.write(*category, text, context),
            DebuggedProgramEvent::SessionEnded => self.end(context),
        }
    }

    /// Begins to collect a session, unless the user has switched that off (DIAGTOOLS-006).
    fn begin(&mut self, context: &mut Context<'_, Self>) {
        let is_wanted = SettingsRegistry::get(context, &ENABLED_SETTING);
        self.last_news = None;
        self.session = is_wanted.then(FollowedSession::default);
        self.tools.update(context, |tools, tools_context| if is_wanted { tools.begin_session(tools_context) } else { tools.skip_session(tools_context) });
    }

    /// Lets the time go on, because the program does: by `step`, or without one.
    fn run(&mut self, step: Option<DebugStepKind>, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        session.clock.get_or_insert_with(SessionClock::start).resume();
        session.awaited_place = None;
        session.ticking = Some(context.spawn(async move |follower, task_context| {
            loop {
                task_context.background_executor().timer(TICK).await;
                if follower.update(task_context, Self::tick).is_err() {
                    break;
                }
            }
        }));
        let resumption = if step.is_some() { Resumption::Step } else { Resumption::Continue };
        self.tools.update(context, |tools, tools_context| tools.go_on(resumption, tools_context));
        self.measure(context);
    }

    /// Lets the time stand still, because the program has paused for `reason` in the thread `thread_id` (DIAGTOOLS-140).
    fn pause(&mut self, reason: PauseReason, thread_id: Option<DebuggedThreadId>, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let time = session.clock.as_ref().map_or_default(SessionClock::pause);
        session.ticking = None;
        session.awaited_place = Some(reason);
        session.awaited_destination = None;
        let lines = session.finish_lines();
        let kind = match reason {
            // A program pauses at its first statement when the user has started it with a step.
            PauseReason::Step | PauseReason::Entry => PauseKind::Step,
            PauseReason::Breakpoint => PauseKind::Breakpoint,
            PauseReason::Exception => PauseKind::Exception,
            PauseReason::Requested => PauseKind::Requested,
            PauseReason::Unknown => PauseKind::Unknown,
        };
        let pause = Pause { kind, place: None, thread: thread_id.and_then(|id| u64::try_from(id.get()).ok()) };
        self.tools.update(context, |tools, tools_context| {
            for line in lines {
                tools.add_output(time, None, &line, tools_context);
            }
            tools.pause(time, pause, tools_context);
        });
    }

    /// Adds to the last pause where the program stands, and where the path of that file leads, each once `service` knows it.
    fn find_place(&mut self, service: &Entity<DebugService>, context: &mut Context<'_, Self>) {
        self.find_file(service, context);
        self.find_destination(service, context);
    }

    /// Adds where the program stands to its pause, once `service` knows it.
    fn find_file(&mut self, service: &Entity<DebugService>, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let Some(reason) = session.awaited_place else { return };
        let place = match service.read(context).paused_frames() {
            // Frames that cannot be listed now can be listed later in the same pause, when a thread becomes known (DEBUGRUN-056).
            None | Some((_, PausedFrames::Unknown | PausedFrames::Refused { .. })) => return,
            // The place of an exception that code without a source threw is the call that led to it (DEBUGRUN-126).
            Some((_, PausedFrames::Listed { frames, .. })) => {
                let newest = if reason == PauseReason::Exception { frames.iter().find(|frame| frame.source.is_some()) } else { frames.first() };
                newest.and_then(|frame| place_of(frame, context))
            }
        };
        session.awaited_place = None;
        session.awaited_destination = place.as_ref().map(|found| found.file.clone());
        if let Some(found) = place {
            self.tools.update(context, |tools, tools_context| tools.place_pause(&found, tools_context));
        }
    }

    /// Adds where the path of the file of the last pause led then, once `service` has found it out, which can be after the program has gone on (DIAGTOOLS-148).
    fn find_destination(&mut self, service: &Entity<DebugService>, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let known = session.awaited_destination.as_ref().and_then(|file| service.read(context).frame_destination(file)).cloned();
        if let Some(destination) = known {
            session.awaited_destination = None;
            self.tools.update(context, |tools, tools_context| tools.follow_place(destination, tools_context));
        }
    }

    /// Adds the lines that the program has written with `text` (DIAGTOOLS-143).
    fn write(&mut self, category: OutputCategory, text: &str, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let lines = match category {
            OutputCategory::StandardOutput => session.output_lines.add(text),
            OutputCategory::StandardError => session.error_lines.add(text),
            OutputCategory::Debugger => return,
        };
        let time = session.time();
        self.tools.update(context, |tools, tools_context| {
            for line in lines {
                tools.add_output(time, None, &line, tools_context);
            }
        });
    }

    /// Ends the session (DIAGTOOLS-100). The measuring ends a moment later, and its threads and connections end by themselves then.
    fn end(&mut self, context: &mut Context<'_, Self>) {
        if self.session.as_ref().is_some_and(|session| session.process_id.is_none()) {
            self.tell_unnamed(context);
        }
        let ended = self.session.take().map(|mut session| {
            let time = session.clock.as_ref().map_or_default(SessionClock::pause);
            if let Some(measuring) = session.measuring.take() {
                self.listen_on(measuring, context);
            }
            (time, session.finish_lines())
        });
        self.tools.update(context, |tools, tools_context| {
            if let Some((time, lines)) = ended {
                for line in lines {
                    tools.add_output(time, None, &line, tools_context);
                }
                tools.advance(time, tools_context);
            }
            tools.end_session(tools_context);
        });
    }

    /// Goes on taking what `measuring` finds out for a moment after the end of its session, because the debugger can tell of the end before the runtime has
    /// told of the last exceptions and collections (DIAGTOOLS-145).
    fn listen_on(&mut self, measuring: RunningMeasuring, context: &mut Context<'_, Self>) {
        let giving_up = context.spawn(async move |follower, task_context| {
            task_context.background_executor().timer(LISTENING_LIMIT).await;
            // Without a follower nobody listens anyway.
            drop(follower.update(task_context, |this, _| this.last_news = None));
        });
        self.last_news = Some((measuring, giving_up));
    }
}

/// What the clock and the measuring tell.
impl SessionFollower {
    /// Tells how long the program has run, and that its process is not known when that takes too long.
    fn tick(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = &self.session else { return };
        let time = session.time();
        let is_overdue = session.process_id.is_none() && time >= self.measuring.naming_limit;
        self.tools.update(context, |tools, tools_context| tools.advance(time, tools_context));
        if is_overdue {
            self.tell_unnamed(context);
        }
    }

    /// Says once, in place of the graphs, that nothing is measured because the process is not known (DIAGTOOLS-141).
    fn tell_unnamed(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut().filter(|session| !session.is_unnamed_told) else { return };
        session.is_unnamed_told = true;
        self.report(NO_PROCESS.to_owned());
        self.tools.update(context, |tools, tools_context| cannot_measure(tools, NO_PROCESS, tools_context));
    }

    /// Begins to measure the program once it runs and its process is known.
    fn measure(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut().filter(|session| session.measuring.is_none()) else { return };
        let Some((process_id, clock)) = session.process_id.zip(session.clock.as_ref()) else { return };
        let (collection, mut events) = (self.measuring.start)(process_id, clock);
        let taking = context.spawn(async move |follower, task_context| {
            while let Some(news) = events.next().await {
                if follower.update(task_context, |this, news_context| this.show(&news, news_context)).is_err() {
                    break;
                }
            }
        });
        session.measuring = Some((collection, taking));
    }

    /// Shows `news`, which the measuring has found out. After the end of the session, that a source tells no more is no problem (DIAGTOOLS-145).
    fn show(&self, news: &[ProcessDiagnosticsEvent], context: &mut Context<'_, Self>) {
        let has_ended = self.session.is_none();
        let problems = self.tools.update(context, |tools, tools_context| {
            let mut problems = Vec::new();
            for event in news {
                match event {
                    ProcessDiagnosticsEvent::UsageMeasured(usage) => {
                        tools.add_memory(usage.time, usage.private_bytes, tools_context);
                        tools.add_processor_share(usage.time, usage.processor_share.percent(), tools_context);
                    }
                    ProcessDiagnosticsEvent::GarbageCollected(collection) => {
                        let generation = u8::try_from(collection.generation.number()).unwrap_or(u8::MAX);
                        tools.add_collection(collection.time, generation, tools_context);
                    }
                    ProcessDiagnosticsEvent::ExceptionThrown(thrown) => {
                        let is_silent = thrown.message.trim().is_empty();
                        let text = if is_silent { thrown.type_name.clone() } else { format!("{}: {}", thrown.type_name, thrown.message) };
                        tools.add_exception(thrown.time, Some(thrown.thread_id), &text, tools_context);
                    }
                    // The sizes of the heap are told to the Memory Profiler alone, which asks for them.
                    ProcessDiagnosticsEvent::HeapTold { .. } => {}
                    ProcessDiagnosticsEvent::SourceFailed { .. } if has_ended => {}
                    ProcessDiagnosticsEvent::SourceFailed { source, error } => problems.extend(show_problem(tools, *source, error, tools_context)),
                }
            }
            problems
        });
        for problem in problems {
            self.report(problem);
        }
    }

    /// Writes `problem` to the output of the tools (DIAGTOOLS-014).
    fn report(&self, problem: String) {
        self.output.append_as(OutputLineKind::Warning, [OutputEntry { text: problem, project_number: None, message: None }]);
    }
}

/// Shows in `tools` that nothing comes from `source` because of `error`, and returns the sentence that says so. Garbage collections that the user does not want
/// to see are not missed (DIAGTOOLS-136).
fn show_problem(
    tools: &mut DiagnosticTools,
    source: DiagnosticSource,
    error: &ProcessDiagnosticsError,
    context: &mut Context<'_, DiagnosticTools>,
) -> Option<String> {
    let sentence = match source {
        DiagnosticSource::ProcessUsage => format!("Nothing can be measured: {error}."),
        DiagnosticSource::GarbageCollections if !tools.collects(DiagnosticTool::MemoryUsage) => return None,
        DiagnosticSource::GarbageCollections => format!("Garbage collections are not shown: {error}."),
        DiagnosticSource::Exceptions => format!("Exceptions are not shown: {error}."),
    };
    match source {
        DiagnosticSource::ProcessUsage => cannot_measure(tools, &sentence, context),
        DiagnosticSource::GarbageCollections | DiagnosticSource::Exceptions => tools.add_runtime_problem(&sentence, context),
    }
    Some(sentence)
}

/// Says in place of both graphs of `tools` why they stay empty, which is `reason`.
fn cannot_measure(tools: &mut DiagnosticTools, reason: &str, context: &mut Context<'_, DiagnosticTools>) {
    for tool in [DiagnosticTool::CpuUsage, DiagnosticTool::MemoryUsage] {
        tools.cannot_collect(tool, reason, context);
    }
}

/// Returns where in the source code `frame` is, as a place that may be opened: the path is a word of another program, so one that no ordinary file has is left
/// out (DEBUGRUN-081).
fn place_of(frame: &CallFrame, app: &App) -> Option<EventPlace> {
    let source = frame.source.as_ref().filter(|_| frame.line > 0)?;
    let path = Path::new(&source.path);
    let is_in_shared_solution = || {
        let solution = SolutionService::main(app)?;
        let folder_holds_it = can_be_file_in_shared_folder(path, solution.read(app).session()?.solution().folder());
        Some(folder_holds_it)
    };
    let may_be_opened = can_be_local_file(path) || is_in_shared_solution().unwrap_or(false);
    may_be_opened.then(|| EventPlace { file: path.to_path_buf(), line: frame.line })
}

#[cfg(test)]
#[path = "../tests/unit/session_follower.rs"]
mod tests;
