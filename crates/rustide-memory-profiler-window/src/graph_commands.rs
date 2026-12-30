//! The commands of the page of a session: for its graph, and for what its program is asked to do (MEMPROF-017 to MEMPROF-024, MEMPROF-140, MEMPROF-147).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, READ_PROGRAM_OUTPUT, RUN_PROGRAMS,
    RegistrationError, SessionTime, TimeSpan,
};

use crate::{
    memory_analysis::MemoryAnalysis,
    memory_graph::MemoryGraph,
    memory_profiler_service::MemoryProfilerService,
    profiled_session::SessionOrigin,
    profiler_commands::{ACTS_ON_PROGRAMS, NOT_OPEN, acting, argument, enable, parameter, register_reading},
};

/// What a command without parameters does with the graph.
type GraphChange = fn(&mut MemoryGraph);

/// Shows the page of the session.
pub(crate) const SHOW_SESSION: CommandId = CommandId::new("memory-profiler.show-session");
/// Shows a shorter part of the time.
pub(crate) const ZOOM_IN_GRAPH: CommandId = CommandId::new("memory-profiler.zoom-in-graph");
/// Shows a longer part of the time.
pub(crate) const ZOOM_OUT_GRAPH: CommandId = CommandId::new("memory-profiler.zoom-out-graph");
/// Shows a stretch of the time.
pub(crate) const SHOW_STRETCH: CommandId = CommandId::new("memory-profiler.show-stretch");
/// Goes on with following the program.
pub(crate) const FOLLOW_GRAPH: CommandId = CommandId::new("memory-profiler.follow-graph");
/// Shows the whole time.
pub(crate) const SHOW_WHOLE_TIME: CommandId = CommandId::new("memory-profiler.show-whole-time");
/// Lets the legend have the sizes at a time.
pub(crate) const POINT_IN_GRAPH: CommandId = CommandId::new("memory-profiler.point-in-graph");
/// Shows unmanaged memory in the graph, or takes it out.
pub(crate) const TOGGLE_UNMANAGED_MEMORY: CommandId = CommandId::new("memory-profiler.toggle-unmanaged-memory");
/// Lets the program collect its garbage.
pub(crate) const COLLECT_GARBAGE: CommandId = CommandId::new("memory-profiler.collect-garbage");
/// Ends the program after a question.
pub(crate) const END_PROGRAM: CommandId = CommandId::new("memory-profiler.end-program");

/// The command of the debugger that ends the program which it runs.
const STOP_DEBUGGING: CommandId = CommandId::new("debug.stop-debugging");

/// How much shorter or longer one step makes the part of the time in view.
const ZOOM_STEP: f64 = 1.5;

/// The answer that ends the program.
const END: QuestionAnswer = QuestionAnswer { id: "end", permissions: &[&RUN_PROGRAMS], is_default: false, is_way_out: false };

/// The answer that lets it run on.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// The question before a program is ended (MEMPROF-020).
const END_QUESTION: QuestionKind = QuestionKind {
    id: "memory-profiler.end-program",
    description: "Whether the program that the Memory Profiler looks at is ended.",
    answers: &[END, CANCEL],
    user_only: None,
};

/// The argument of the commands that change how much of the time is in view.
const ZOOM_PARAMETERS: &[CommandParameter] =
    &[parameter("time", "The time that stays where it is, in milliseconds since the session began. Without it, it is the middle of what is in view.")];

/// The arguments that name a stretch.
const STRETCH_PARAMETERS: &[CommandParameter] = &[
    parameter("start", "Where the stretch begins, in milliseconds since the session began. It has to be given."),
    parameter("end", "Where it ends, in milliseconds since the session began. It has to be given."),
];

/// The argument that names a time in the graph.
const POINT_PARAMETERS: &[CommandParameter] =
    &[parameter("time", "The time whose sizes are told, in milliseconds since the session began. Without it, the present sizes are told.")];

/// Registers the commands of the page, which act on the document of `service` that was in front last.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command or the question is registered already.
pub(crate) fn register_graph_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    QuestionService::register(app, END_QUESTION)?;
    register_views_of_time(app, service)?;
    register_requests(app, service)?;
    Ok(())
}

/// Registers the commands that change what is in view.
fn register_views_of_time(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let show = acting(service, |this, _, context| this.show_session(context));
    register_reading(app, Command::new(SHOW_SESSION, "Show Memory Session"), show)?;
    enable(app, SHOW_SESSION, service, MemoryAnalysis::check_session);
    for (id, label, factor) in [(ZOOM_IN_GRAPH, "Zoom In Memory Graph", ZOOM_STEP.recip()), (ZOOM_OUT_GRAPH, "Zoom Out Memory Graph", ZOOM_STEP)] {
        let zoom = acting(service, move |this, arguments, context| {
            let time = optional_time(arguments)?;
            this.change_graph(|graph| graph.zoom(time, factor), context)
        });
        register_reading(app, Command::new(id, label).with_parameters(ZOOM_PARAMETERS), zoom)?;
    }
    let stretch = acting(service, |this, arguments, context| {
        let (start, end) = (time_argument(arguments, "start")?, time_argument(arguments, "end")?);
        if start >= end {
            return Err("start has to be before end.".to_owned());
        }
        this.change_graph(|graph| graph.show_stretch(TimeSpan::new(start, end)), context)
    });
    register_reading(app, Command::new(SHOW_STRETCH, "Show Stretch of Memory Graph").with_parameters(STRETCH_PARAMETERS), stretch)?;
    let point = acting(service, |this, arguments, context| {
        let time = optional_time(arguments)?;
        this.change_graph(|graph| graph.point_at(time), context)
    });
    register_reading(app, Command::new(POINT_IN_GRAPH, "Point in Memory Graph").with_parameters(POINT_PARAMETERS), point)?;
    let simple: [(CommandId, &'static str, GraphChange); 3] = [
        (FOLLOW_GRAPH, "Follow Memory Graph", MemoryGraph::follow),
        (SHOW_WHOLE_TIME, "Show Whole Time of Memory Graph", MemoryGraph::show_whole),
        (TOGGLE_UNMANAGED_MEMORY, "Show Unmanaged Memory", MemoryGraph::toggle_unmanaged),
    ];
    for (id, label, change) in simple {
        register_reading(app, Command::new(id, label), acting(service, move |this, _, context| this.change_graph(change, context)))?;
    }
    for id in [ZOOM_IN_GRAPH, ZOOM_OUT_GRAPH, SHOW_STRETCH, POINT_IN_GRAPH, FOLLOW_GRAPH, SHOW_WHOLE_TIME, TOGGLE_UNMANAGED_MEMORY] {
        enable(app, id, service, |this| this.graph().map(drop));
    }
    Ok(())
}

/// Registers what the program is asked to do.
fn register_requests(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let collect = acting(service, |this, _, context| this.collect_garbage(context));
    CommandDispatcher::register(app, Command::new(COLLECT_GARBAGE, "Collect Garbage").with_agent_access(ACTS_ON_PROGRAMS), Some(collect))?;
    enable(app, COLLECT_GARBAGE, service, MemoryAnalysis::check_can_collect);
    let ended = service.clone();
    let end: CommandHandler = Rc::new(move |_, handler_app| {
        let analysis = ended.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        ask_and_end(&analysis, handler_app)
    });
    CommandDispatcher::register(app, Command::new(END_PROGRAM, "End Profiled Program").with_agent_access(ACTS_ON_PROGRAMS), Some(end))?;
    enable(app, END_PROGRAM, service, MemoryAnalysis::check_can_end);
    Ok(())
}

/// Returns the time that the argument `name` gives.
///
/// # Errors
///
/// Returns that it is missing or no time.
pub(crate) fn time_argument(arguments: &CommandArguments, name: &str) -> Result<SessionTime, String> {
    let number = argument(arguments, name)?.parse::<f64>().ok().filter(|time| time.is_finite() && *time >= 0.0);
    number.map(SessionTime::from_milliseconds).ok_or_else(|| format!("{name} must be a number of milliseconds, 0 or more."))
}

/// Returns the time that the argument `time` gives, if it is there.
///
/// # Errors
///
/// Returns that it is no time.
fn optional_time(arguments: &CommandArguments) -> Result<Option<SessionTime>, String> {
    arguments.get("time").map(|_| time_argument(arguments, "time")).transpose()
}

/// Asks whether the program of `analysis` is ended, and ends it then. One that is debugged is ended by the debugger.
///
/// # Errors
///
/// Returns why it cannot be ended, or that the question cannot be asked.
fn ask_and_end(analysis: &Entity<MemoryAnalysis>, app: &mut App) -> Result<(), String> {
    let shown = analysis.read(app);
    shown.check_can_end()?;
    let session = shown.session().ok_or(NOT_OPEN)?;
    let (is_debugged, program) = (session.origin == SessionOrigin::Debugged, session.memory.program());
    let item = QuestionItem::new(program.name.clone()).with_detail(format!("process {}", program.process_id));
    let question = Question {
        kind: END_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "End Program".into(),
        text: "The program will be ended at once. What it has not saved is lost. Its snapshots and its graph stay.".into(),
        items: vec![item.guarded(Some(&READ_PROGRAM_OUTPUT), "The profiled program")],
        note: None,
        labels: vec![(END.id, "End Program".into()), (CANCEL.id, "Cancel".into())],
    };
    let asked = analysis.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer != END.id {
            return;
        }
        if is_debugged {
            let outcome = CommandDispatcher::run(STOP_DEBUGGING, &CommandArguments::default(), answer_app);
            tracing::debug!(?outcome, "the debugged program was to be ended");
        } else {
            let outcome = asked.update(answer_app, MemoryAnalysis::stop_program);
            tracing::debug!(?outcome, "the profiled program was to be ended");
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}
