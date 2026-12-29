//! The [`FakeDebuggedProgram`] type.

use std::{
    collections::VecDeque,
    fmt, mem,
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};

use crate::{
    AdapterRequest, BreakpointLine, LaunchRequest, SourceFile,
    fixtures::{
        FakeAdapterProcess, ReceivedMessage,
        fake_debug_adapter::{FakeBehavior, NO_VALUE},
    },
};

/// The identifier of the one thread that the program of a debugger that answers by itself has.
const MAIN_THREAD: i64 = 1;

/// The identifier of the process of the program of a debugger that answers by itself.
const PROCESS_ID: u32 = 4242;

/// The number of the set that holds the local variables, the one scope that a debugger which answers by itself has.
const LOCALS_SET: u32 = 1;

/// What a debugger that answers by itself gets to work on.
pub(crate) enum Served {
    /// A message of the client.
    Message(ReceivedMessage),
    /// What the test says happens to the program.
    Directive(ProgramDirective),
    /// The client closed the connection.
    Closed,
}

/// What a test says happens to the program of a debugger that answers by itself.
pub(crate) enum ProgramDirective {
    /// The program pauses for the reason the protocol names so, with more about it.
    Pause(String, Option<String>),
    /// The program or the debugger writes the text, in the category the protocol names so.
    Write(String, String),
    /// The debugger sends the event that the protocol names so, with the body.
    Report(String, Value),
    /// The program ends with the exit code.
    Exit(i64),
    /// The debugger gives the answers that it has held back so far.
    AnswerLate,
    /// The debugger ends without a word.
    Crash,
    /// The debugger answers nothing more by itself and goes to the test, which plays it from here on.
    HandOver(Sender<FakeAdapterProcess>),
}

/// The requests a debugger that answers by itself has received, and what tells a waiting test of a new one.
pub(crate) type ReceivedRequests = Arc<(Mutex<Vec<AdapterRequest>>, Condvar)>;

/// The program of a debugger of [`crate::fixtures::FakeDebugAdapter::answering`], as the test steers it: what happens to
/// it that no request asks for, and which requests its debugger has received.
pub struct FakeDebuggedProgram {
    /// Where the test's words to the debugger go.
    directives: Sender<Served>,
    /// The requests the debugger has received so far, oldest first.
    requests: ReceivedRequests,
    /// How long to wait for a request before reporting that it did not come.
    wait_limit: Duration,
}

impl FakeDebuggedProgram {
    /// Creates the program of the debugger that takes the test's words from `directives` and records its requests in `requests`.
    pub(crate) const fn new(directives: Sender<Served>, requests: ReceivedRequests, wait_limit: Duration) -> Self {
        Self { directives, requests, wait_limit }
    }

    /// Makes the program pause for `reason`, as the protocol names it: `breakpoint` or `exception`, for example.
    pub fn pause(&self, reason: &str) {
        self.tell(ProgramDirective::Pause(reason.to_owned(), None));
    }

    /// Makes the program pause for `reason`, as the protocol names it, with `text` as what the debugger says about it.
    pub fn pause_saying(&self, reason: &str, text: &str) {
        self.tell(ProgramDirective::Pause(reason.to_owned(), Some(text.to_owned())));
    }

    /// Makes the debugger report `text` as written in `category`, as the protocol names it: `stdout`, `stderr` or `console`.
    pub fn write(&self, category: &str, text: &str) {
        self.tell(ProgramDirective::Write(category.to_owned(), text.to_owned()));
    }

    /// Makes the debugger send the event `event` with `body`, both as the protocol writes them: a `module` that was loaded or a `thread` that ended,
    /// for example.
    pub fn report(&self, event: &str, body: Value) {
        self.tell(ProgramDirective::Report(event.to_owned(), body));
    }

    /// Makes the program end by itself with `exit_code`.
    pub fn exit(&self, exit_code: i64) {
        self.tell(ProgramDirective::Exit(exit_code));
    }

    /// Makes the debugger give every answer that it has held back so far ([`crate::fixtures::FakeDebugAdapter::hold_next_answer`]), the oldest first.
    pub fn answer_late(&self) {
        self.tell(ProgramDirective::AnswerLate);
    }

    /// Makes the debugger end without a word, as one that breaks down does.
    pub fn crash(&self) {
        self.tell(ProgramDirective::Crash);
    }

    /// Ends the debugger's answering by itself and returns it, so that the test plays it from here on, as a debugger that no longer does what it is asked:
    /// what the client writes from then on stays without an answer unless the test gives one. The returned debugger holds every message the client has
    /// written so far. A debugger is taken over once; `None` when it is gone already or does not come in time.
    pub fn take_over(&self) -> Option<FakeAdapterProcess> {
        let (taker, handed_over) = mpsc::channel();
        self.tell(ProgramDirective::HandOver(taker));
        handed_over.recv_timeout(self.wait_limit).ok()
    }

    /// Returns every request the debugger has received so far while it answered by itself, oldest first.
    pub fn requests(&self) -> Vec<AdapterRequest> {
        self.requests.0.lock().clone()
    }

    /// Returns the first request the debugger has received for which `is_wanted` holds, waiting for it if it has not
    /// come yet; `None` when none comes in time.
    pub fn wait_for_request(&self, is_wanted: impl Fn(&AdapterRequest) -> bool) -> Option<AdapterRequest> {
        let deadline = Instant::now() + self.wait_limit;
        let mut requests = self.requests.0.lock();
        loop {
            if let Some(request) = requests.iter().find(|request| is_wanted(request)) {
                return Some(request.clone());
            }
            if self.requests.1.wait_until(&mut requests, deadline).timed_out() {
                return None;
            }
        }
    }

    /// Hands `directive` to the debugger.
    fn tell(&self, directive: ProgramDirective) {
        if self.directives.send(Served::Directive(directive)).is_err() {
            tracing::trace!("the fake debugger is gone already");
        }
    }
}

impl fmt::Debug for FakeDebuggedProgram {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FakeDebuggedProgram").field("requests", &self.requests.0.lock()).finish_non_exhaustive()
    }
}

/// Plays the debugger `process` by itself until the client closes the connection, disconnects, or the test makes the
/// debugger end: answers each request as `behavior` says, with the events that belong to it, and records it in `requests`.
pub(crate) fn serve(mut process: FakeAdapterProcess, behavior: &Mutex<FakeBehavior>, requests: &(Mutex<Vec<AdapterRequest>>, Condvar)) {
    let mut program = ServedProgram::default();
    while let Some(served) = process.next_served() {
        let is_going_on = match served {
            Served::Message(ReceivedMessage::Request { sequence, request }) => {
                requests.0.lock().push(request.clone());
                requests.1.notify_all();
                if let AdapterRequest::Launch(launched) = &request {
                    program.launch = Some(launched.clone());
                }
                answer(&mut process, behavior, sequence, &request, &mut program)
            }
            Served::Message(ReceivedMessage::Refusal { .. }) => Some(()),
            Served::Directive(ProgramDirective::HandOver(taker)) => {
                if taker.send(process).is_err() {
                    tracing::trace!("the test no longer takes the fake debugger");
                }
                return;
            }
            Served::Directive(directive) => follow(&mut process, directive, &mut program),
            Served::Closed => None,
        };
        if is_going_on.is_none() {
            return;
        }
    }
}

/// What a debugger that answers by itself knows of the program it debugs.
#[derive(Default)]
struct ServedProgram {
    /// The program, once the client handed it over.
    launch: Option<LaunchRequest>,
    /// Whether the program was started.
    has_started: bool,
    /// The identifier of the breakpoint that the client set last.
    last_breakpoint_id: i64,
    /// The breakpoints that were set before the program started, each with its identifier, its line and its file: they wait for their code.
    waiting_breakpoints: Vec<(i64, u32, SourceFile)>,
    /// The answers that are held back, each with the number and the command of its request, the oldest first.
    late_answers: Vec<(u64, &'static str, Value)>,
}

/// Returns the breakpoint `id` at `line` of `source` as a debugger writes one whose code is loaded.
fn bound_breakpoint(id: i64, line: u32, source: &SourceFile) -> Value {
    json!({"id": id, "line": line, "endLine": line, "verified": true, "source": source})
}

/// Answers the request `request`, sent as `sequence`, as `behavior` says. Returns `None` when the debugger is done: the
/// client asked it to disconnect, or no longer reads.
fn answer(
    process: &mut FakeAdapterProcess,
    behavior: &Mutex<FakeBehavior>,
    sequence: u64,
    request: &AdapterRequest,
    program: &mut ServedProgram,
) -> Option<()> {
    let command = request.command();
    let refusal = {
        let behavior = behavior.lock();
        if behavior.unanswered.contains(command) {
            return Some(());
        }
        behavior.refused.get(command).cloned()
    };
    if let Some(message) = refusal {
        return process.refuse(sequence, command, &message).ok();
    }
    let thread = json!({"threadId": MAIN_THREAD});
    let stopped = |reason: &str| json!({"reason": reason, "threadId": MAIN_THREAD, "allThreadsStopped": true});
    let continued = json!({"threadId": MAIN_THREAD, "allThreadsContinued": true});
    match request {
        AdapterRequest::Initialize { .. } => {
            process.respond(sequence, command, &json!({"supportsConfigurationDoneRequest": true})).ok()?;
            process.send_event("initialized", &json!({})).ok()
        }
        AdapterRequest::ConfigurationDone => {
            let process_id = behavior.lock().process_ids.pop_front().unwrap_or(PROCESS_ID);
            start_program(process, sequence, process_id, program)
        }
        AdapterRequest::Threads => list_threads(process, behavior, sequence),
        AdapterRequest::Resume { .. } => {
            process.send_event("continued", &continued).ok()?;
            process.respond(sequence, command, &continued).ok()
        }
        AdapterRequest::Pause { .. } => {
            process.send_event("stopped", &stopped("pause")).ok()?;
            process.respond(sequence, command, &thread).ok()
        }
        AdapterRequest::StepOver { .. } | AdapterRequest::StepInto { .. } | AdapterRequest::StepOut { .. } => {
            process.send_event("continued", &continued).ok()?;
            process.respond(sequence, command, &json!({})).ok()?;
            process.send_event("stopped", &stopped("step")).ok()
        }
        AdapterRequest::StackTrace { thread_id, first_frame, frame_limit } => {
            list_frames(process, behavior, sequence, (thread_id.get(), *first_frame, *frame_limit), program)
        }
        AdapterRequest::ExceptionInfo { .. } => describe_exception(process, behavior, sequence),
        AdapterRequest::Scopes { .. } => {
            let scopes: Vec<Value> = {
                let behavior = behavior.lock();
                let count = |set: u32| behavior.variables.get(&set).map_or(0, Vec::len);
                let scope = |set: &u32| json!({"name": "Locals", "variablesReference": set, "namedVariables": count(*set), "expensive": false});
                behavior.scopes.as_deref().unwrap_or(&[LOCALS_SET]).iter().map(scope).collect()
            };
            process.respond(sequence, command, &json!({"scopes": scopes})).ok()
        }
        AdapterRequest::Variables { set, first, count } => list_variables(process, behavior, sequence, (set.get(), *first, *count), program),
        AdapterRequest::Evaluate { expression, .. } => evaluate(process, behavior, sequence, expression, program),
        AdapterRequest::SetExpression { expression, value, .. } => set_value(process, behavior, sequence, (expression, value)),
        AdapterRequest::SetBreakpoints { source, breakpoints } => take_breakpoints(process, sequence, (source, breakpoints), program),
        AdapterRequest::Disconnect { .. } => {
            process.respond(sequence, command, &json!({})).ok()?;
            None
        }
        AdapterRequest::Cancel { .. } => process.refuse(sequence, command, "CancelRequest is not supported for requestId.").ok(),
        AdapterRequest::Launch(_) | AdapterRequest::SetExceptionBreakpoints { .. } => process.respond(sequence, command, &json!({})).ok(),
    }
}

/// Answers the request `sequence`, which says that nothing more is to be set, as a debugger that starts `program` now as the process `process_id`: the process
/// and its thread are reported, the breakpoints that waited for their code are bound, and the program pauses at once when it was to pause at its first
/// statement.
fn start_program(process: &mut FakeAdapterProcess, sequence: u64, process_id: u32, program: &mut ServedProgram) -> Option<()> {
    let name = program.launch.as_ref().map_or("program", |launch| launch.program.as_str());
    let started = json!({"name": name, "systemProcessId": process_id, "isLocalProcess": true, "startMethod": "launch"});
    process.send_event("process", &started).ok()?;
    process.respond(sequence, "configurationDone", &json!({})).ok()?;
    process.send_event("thread", &json!({"reason": "started", "threadId": MAIN_THREAD})).ok()?;
    program.has_started = true;
    for (id, line, source) in mem::take(&mut program.waiting_breakpoints) {
        process.send_event("breakpoint", &json!({"reason": "changed", "breakpoint": bound_breakpoint(id, line, &source)})).ok()?;
    }
    if program.launch.as_ref().is_some_and(|launch| launch.should_stop_at_entry) {
        process.send_event("stopped", &json!({"reason": "entry", "threadId": MAIN_THREAD, "allThreadsStopped": true})).ok()?;
    }
    Some(())
}

/// Answers the request `sequence` for the threads with those that `behavior` holds, or with the main thread when it holds none.
fn list_threads(process: &mut FakeAdapterProcess, behavior: &Mutex<FakeBehavior>, sequence: u64) -> Option<()> {
    let given = behavior.lock().threads.clone();
    let threads = if given.is_empty() { vec![json!({"id": MAIN_THREAD, "name": "Main Thread"})] } else { given };
    process.respond(sequence, "threads", &json!({"threads": threads})).ok()
}

/// Answers the request `sequence` for the frames of the thread `thread_id` from `first_frame` on, at most `frame_limit` of them or all for zero, as `behavior`
/// says: with a body that the test gave, or with the frames that it holds or reads out of a text. An answer that is to come late is left to `program`.
fn list_frames(
    process: &mut FakeAdapterProcess,
    behavior: &Mutex<FakeBehavior>,
    sequence: u64,
    (thread_id, first_frame, frame_limit): (i64, u32, u32),
    program: &mut ServedProgram,
) -> Option<()> {
    let of_thread = behavior.lock().thread_frames.get(&thread_id).cloned();
    if let Some(all) = of_thread {
        let listed = part_of(&all, first_frame, frame_limit);
        return process.respond(sequence, "stackTrace", &json!({"stackFrames": listed, "totalFrames": all.len()})).ok();
    }
    let (late, given, all, from_text) = {
        let mut behavior = behavior.lock();
        (behavior.late_frames_body.take(), behavior.frames_body.clone(), behavior.frames.clone(), behavior.frames_from_text.clone())
    };
    if let Some(body) = late {
        program.late_answers.push((sequence, "stackTrace", body));
        return Some(());
    }
    let body = given.unwrap_or_else(|| {
        let listed = part_of(&all, first_frame, frame_limit);
        let read = part_of(&from_text, first_frame, frame_limit);
        let has_line = listed.first().is_none_or(|newest| newest["line"] != 0);
        let (frames, total) = if has_line || read.is_empty() { (listed, all.len()) } else { (read, from_text.len()) };
        json!({"stackFrames": frames, "totalFrames": total})
    });
    process.respond(sequence, "stackTrace", &body).ok()
}

/// Answers the request `sequence` for the exception that the program is paused at with the one that `behavior` holds.
fn describe_exception(process: &mut FakeAdapterProcess, behavior: &Mutex<FakeBehavior>, sequence: u64) -> Option<()> {
    let exception = behavior.lock().exception.clone();
    match exception {
        Some(exception) => process.respond(sequence, "exceptionInfo", &exception).ok(),
        None => process.refuse(sequence, "exceptionInfo", "the thread is not paused at an exception").ok(),
    }
}

/// Answers the request `sequence` for the value of `expression` with the one that `behavior` has for it now, or refuses it when there is none. An answer that
/// is to come late is left to `program`.
fn evaluate(process: &mut FakeAdapterProcess, behavior: &Mutex<FakeBehavior>, sequence: u64, expression: &str, program: &mut ServedProgram) -> Option<()> {
    let (late, set, count) = {
        let mut behavior = behavior.lock();
        let set = behavior.value_sets.get(expression).copied();
        let count = set.and_then(|set| behavior.variables.get(&set)).map(Vec::len);
        (behavior.late_values.remove(expression), set, count)
    };
    let answer = |value: String| {
        let type_name = if value == NO_VALUE { "void" } else { "" };
        let mut body = json!({"result": value, "type": type_name, "variablesReference": set.unwrap_or_default()});
        if let (Some(fields), Some(count)) = (body.as_object_mut(), count) {
            fields.insert("namedVariables".to_owned(), json!(count));
        }
        body
    };
    if let Some(value) = late {
        program.late_answers.push((sequence, "evaluate", answer(value)));
        return Some(());
    }
    match next_value(behavior, expression) {
        Some(value) => process.respond(sequence, "evaluate", &answer(value)).ok(),
        None => process.refuse(sequence, "evaluate", "error: the expression has no value here").ok(),
    }
}

/// Answers the request `sequence`, which sets `expression` to `value`, and has `behavior` give that value from now on.
fn set_value(process: &mut FakeAdapterProcess, behavior: &Mutex<FakeBehavior>, sequence: u64, (expression, value): (&str, &str)) -> Option<()> {
    behavior.lock().values.insert(expression.to_owned(), VecDeque::from([value.to_owned()]));
    process.respond(sequence, "setExpression", &json!({"value": value})).ok()
}

/// Returns the value that `behavior` has for `expression` now, and goes on to the next one when there is one.
fn next_value(behavior: &Mutex<FakeBehavior>, expression: &str) -> Option<String> {
    let mut behavior = behavior.lock();
    let values = behavior.values.get_mut(expression)?;
    if values.len() > 1 { values.pop_front() } else { values.front().cloned() }
}

/// Answers the request `sequence` for the variables of the set with the number `set` from `first` on, at most `limit` of them or all for zero, as `behavior`
/// says: with a body that the test gave, or with those that it holds. An answer that is to come late is left to `program`.
fn list_variables(
    process: &mut FakeAdapterProcess,
    behavior: &Mutex<FakeBehavior>,
    sequence: u64,
    (set, first, limit): (u32, u32, u32),
    program: &mut ServedProgram,
) -> Option<()> {
    let (late, given, all) = {
        let mut behavior = behavior.lock();
        (behavior.late_bodies.remove(&set), behavior.set_bodies.get(&set).cloned(), behavior.variables.get(&set).cloned().unwrap_or_default())
    };
    if let Some(body) = late {
        program.late_answers.push((sequence, "variables", body));
        return Some(());
    }
    let body = given.unwrap_or_else(|| json!({"variables": part_of(&all, first, limit)}));
    process.respond(sequence, "variables", &body).ok()
}

/// Returns the part of `all` that begins after the first `first` and holds at most `limit` of them, or all the rest for zero.
fn part_of(all: &[Value], first: u32, limit: u32) -> Vec<&Value> {
    let first = usize::try_from(first).unwrap_or(usize::MAX);
    let limit = if limit == 0 { usize::MAX } else { usize::try_from(limit).unwrap_or(usize::MAX) };
    all.iter().skip(first).take(limit).collect()
}

/// Answers the request `sequence`, which sets `breakpoints` in `source`: each gets an identifier of its own, and is bound at once when `program` was
/// started; before that it waits for its code.
fn take_breakpoints(
    process: &mut FakeAdapterProcess,
    sequence: u64,
    (source, breakpoints): (&SourceFile, &[BreakpointLine]),
    program: &mut ServedProgram,
) -> Option<()> {
    let mut statuses = Vec::new();
    for breakpoint in breakpoints {
        program.last_breakpoint_id = program.last_breakpoint_id.saturating_add(1);
        let id = program.last_breakpoint_id;
        if program.has_started {
            statuses.push(bound_breakpoint(id, breakpoint.line, source));
        } else {
            program.waiting_breakpoints.push((id, breakpoint.line, source.clone()));
            let message = "The breakpoint is pending and will be resolved when debugging starts.";
            statuses.push(json!({"id": id, "line": breakpoint.line, "verified": false, "message": message}));
        }
    }
    process.respond(sequence, "setBreakpoints", &json!({"breakpoints": statuses})).ok()
}

/// Makes what `directive` says happen to `program`. Returns `None` when the debugger is done: it was made to end, or the client no
/// longer reads.
fn follow(process: &mut FakeAdapterProcess, directive: ProgramDirective, program: &mut ServedProgram) -> Option<()> {
    match directive {
        ProgramDirective::Pause(reason, text) => {
            let mut body = json!({"reason": reason, "threadId": MAIN_THREAD, "allThreadsStopped": true});
            if let (Some(fields), Some(text)) = (body.as_object_mut(), text) {
                fields.insert("text".to_owned(), json!(text));
            }
            process.send_event("stopped", &body).ok()
        }
        ProgramDirective::Write(category, text) => process.send_event("output", &json!({"category": category, "output": text})).ok(),
        ProgramDirective::Report(event, body) => process.send_event(&event, &body).ok(),
        ProgramDirective::Exit(exit_code) => {
            process.send_event("exited", &json!({"exitCode": exit_code})).ok()?;
            process.send_event("terminated", &json!({})).ok()
        }
        ProgramDirective::AnswerLate => {
            mem::take(&mut program.late_answers).iter().try_for_each(|(sequence, command, body)| process.respond(*sequence, command, body).ok())
        }
        ProgramDirective::Crash | ProgramDirective::HandOver(_) => None,
    }
}
