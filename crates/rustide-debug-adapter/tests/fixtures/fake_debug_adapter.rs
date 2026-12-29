//! The [`FakeDebugAdapter`] and [`FakeAdapterProcess`] types.

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fmt,
    future::Future,
    io::{self, BufReader, PipeReader, PipeWriter, Write},
    mem,
    pin::pin,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread},
    time::{Duration, Instant},
};

use async_channel::Receiver as EventReceiver;
use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};

use crate::{
    ANSWER_TIME_LIMIT, AdapterConnection, AdapterRequest, DebugAdapterClient, DebugAdapterError, DebugAdapterEvent,
    fixtures::{
        FakeDebuggedProgram,
        fake_debugged_program::{Served, serve},
    },
    read_adapter_message, write_adapter_message,
};

/// How long the fake waits for something a client should do before it reports that it did not happen. It only guards
/// against a test hanging, and is generous enough that a correct client always makes it, on a machine that is busy with
/// other work too; no test asserts how long anything takes.
const DEFAULT_WAIT_LIMIT: Duration = Duration::from_secs(120);

/// What a debugger that answers by itself tells of a call without a result.
pub(crate) const NO_VALUE: &str = "Expression has been evaluated and has no value";

/// How long [`FakeDebugAdapter::wait_until`] lets pass before it looks again.
const LOOK_INTERVAL: Duration = Duration::from_millis(5);

/// A debugger for tests. Each [`DebugAdapterClient`] made by [`FakeDebugAdapter::client`] connects to it over in-memory
/// pipes.
///
/// The fake made by [`FakeDebugAdapter::default`] is played by the test: the debugger a client starts arrives as a
/// [`FakeAdapterProcess`], through which the test sends the debugger's messages and reads the client's. The fake made
/// by [`FakeDebugAdapter::answering`] answers by itself, as a debugger whose program runs until the test says
/// otherwise: the program of each debugger a client starts arrives as a [`FakeDebuggedProgram`].
#[derive(Debug)]
pub struct FakeDebugAdapter {
    /// Where the clients' connect functions deliver the debuggers they start.
    started_sender: Sender<FakeAdapterProcess>,
    /// The debuggers the clients started that the test has not taken yet, oldest first.
    started: Receiver<FakeAdapterProcess>,
    /// Where the clients' connect functions deliver the programs of the debuggers that answer by themselves.
    programs_sender: Sender<FakeDebuggedProgram>,
    /// The programs of the debuggers that answer by themselves that the test has not taken yet, oldest first.
    programs: Receiver<FakeDebuggedProgram>,
    /// How the fake's debuggers behave.
    behavior: Arc<Mutex<FakeBehavior>>,
    /// How long to wait for something a client should do before reporting that it did not happen.
    wait_limit: Duration,
}

/// How the debuggers of a [`FakeDebugAdapter`] behave.
#[derive(Debug, Default)]
pub(crate) struct FakeBehavior {
    /// Whether the next start fails, as a debugger that cannot be started does.
    is_next_start_failing: bool,
    /// Whether the debuggers answer by themselves.
    is_answering: bool,
    /// How many debuggers were started so far.
    start_count: usize,
    /// The identifiers of the processes of the next programs of debuggers that answer by themselves, the next one first.
    pub(crate) process_ids: VecDeque<u32>,
    /// The commands that a debugger which answers by itself refuses, each with what it says.
    pub(crate) refused: HashMap<String, String>,
    /// The commands that a debugger which answers by itself leaves without an answer.
    pub(crate) unanswered: HashSet<String>,
    /// The frames that a debugger which answers by itself lists for a paused thread, the newest first, each as the protocol writes it.
    pub(crate) frames: Vec<Value>,
    /// The threads that a debugger which answers by itself lists, each as the protocol writes it; empty for the main thread alone.
    pub(crate) threads: Vec<Value>,
    /// The frames that a debugger which answers by itself lists for single threads in place of `frames`, by the thread's number.
    pub(crate) thread_frames: BTreeMap<i64, Vec<Value>>,
    /// The frames that a debugger which answers by itself reads out of the text of an exception, each as the protocol writes it; empty when it reads none.
    pub(crate) frames_from_text: Vec<Value>,
    /// The body with which a debugger that answers by itself answers every request for frames, whatever part was asked for; `None` when it lists `frames`.
    pub(crate) frames_body: Option<Value>,
    /// The body of the answer to the next request for frames, which comes only when the test says so.
    pub(crate) late_frames_body: Option<Value>,
    /// The variables that a debugger which answers by itself lists for each set, by the set's number, each as the protocol writes it.
    pub(crate) variables: BTreeMap<u32, Vec<Value>>,
    /// The values that a debugger which answers by itself gives each expression, the next one first; the last one stays.
    pub(crate) values: HashMap<String, VecDeque<String>>,
    /// The values in the answers to the next request to evaluate an expression, by the expression, which come only when the test says so.
    pub(crate) late_values: HashMap<String, String>,
    /// The numbers of the sets that hold the members of the values of expressions, by the expression.
    pub(crate) value_sets: HashMap<String, u32>,
    /// The numbers of the sets that are the scopes of every frame of a debugger which answers by itself; `None` for the local variables alone.
    pub(crate) scopes: Option<Vec<u32>>,
    /// The bodies with which a debugger that answers by itself answers every request about a set, by the set's number, whatever part was asked for.
    pub(crate) set_bodies: BTreeMap<u32, Value>,
    /// The bodies of the answers to the next request about a set, by the set's number, which come only when the test says so.
    pub(crate) late_bodies: BTreeMap<u32, Value>,
    /// The exception that a debugger which answers by itself says its thread is paused at, as the protocol writes it; `None` when it is at none.
    pub(crate) exception: Option<Value>,
}

impl FakeDebugAdapter {
    /// Creates a fake whose debuggers answer every request by themselves, as a debugger that does what it is asked, with
    /// the events that belong to it: the program starts when the configuration is done, pauses when it is asked to or a
    /// step ends, and runs on when it is told. What else happens to the program, the test says through its
    /// [`FakeDebuggedProgram`].
    pub fn answering() -> Self {
        let fake = Self::default();
        fake.behavior.lock().is_answering = true;
        fake
    }

    /// Returns a client whose debugger is this fake, with the time limit for answers that Rustide uses.
    pub fn client(&self) -> DebugAdapterClient {
        self.client_with_time_limit(ANSWER_TIME_LIMIT)
    }

    /// Returns a client whose debugger is this fake, and whose requests wait `answer_time_limit` for their answer.
    ///
    /// A short limit is for a client none of whose requests is answered. When an answer has to come first, take [`FakeDebugAdapter::client`] and shorten
    /// the limit with [`DebugAdapterClient::set_answer_time_limit`] once that answer is there: how fast the fake answers depends on the machine.
    pub fn client_with_time_limit(&self, answer_time_limit: Duration) -> DebugAdapterClient {
        DebugAdapterClient::with_connection(self.connector(), answer_time_limit)
    }

    /// Returns a function that starts a debugger of this fake each time it is called, for a client or for whatever
    /// starts the debugger of each debugging session.
    pub fn connector(&self) -> impl Fn() -> Result<AdapterConnection, DebugAdapterError> + Clone + Send + Sync + use<> + 'static {
        let starts = self.starts();
        move || connect(&starts)
    }

    /// Makes the next start fail with [`DebugAdapterError::StartFailed`].
    pub fn fail_next_start(&self) {
        self.behavior.lock().is_next_start_failing = true;
    }

    /// Gives the next programs of the debuggers that answer by themselves the process identifiers `process_ids`, one each in the order in which the programs
    /// start. Every other program gets the same one.
    pub fn set_process_ids(&self, process_ids: &[u32]) {
        self.behavior.lock().process_ids = process_ids.iter().copied().collect();
    }

    /// Makes the debuggers that answer by themselves answer the requests with the command `command` again, which they refused or left without an answer.
    pub fn answer_again(&self, command: &str) {
        let mut behavior = self.behavior.lock();
        behavior.refused.remove(command);
        behavior.unanswered.remove(command);
    }

    /// Makes the debuggers that answer by themselves refuse every request with the command `command`, as the protocol
    /// names it, saying `message`.
    pub fn refuse(&self, command: &str, message: &str) {
        self.behavior.lock().refused.insert(command.to_owned(), message.to_owned());
    }

    /// Makes the debuggers that answer by themselves list `frames` for a paused thread, the newest first, each as the
    /// protocol writes a frame. Until a test says so they list none.
    pub fn set_frames(&self, frames: Vec<Value>) {
        self.behavior.lock().frames = frames;
    }

    /// Makes the debuggers that answer by themselves list `threads`, each as the protocol writes a thread. Until a test says so they list the main thread.
    pub fn set_threads(&self, threads: Vec<Value>) {
        self.behavior.lock().threads = threads;
    }

    /// Makes the debuggers that answer by themselves list `frames` for the thread with the number `thread_id`, the newest first, in place of those of
    /// [`FakeDebugAdapter::set_frames`].
    pub fn set_frames_of_thread(&self, thread_id: i64, frames: Vec<Value>) {
        self.behavior.lock().thread_frames.insert(thread_id, frames);
    }

    /// Makes the debuggers that answer by themselves read `frames` out of the text of an exception, each as the protocol writes a frame. They list the part
    /// of these that was asked for, if there is any, in place of frames of which the newest has no line, as the debugger that Rustide ships does.
    pub fn set_frames_from_text(&self, frames: Vec<Value>) {
        self.behavior.lock().frames_from_text = frames;
    }

    /// Makes the debuggers that answer by themselves answer every request for frames with `body` as it is, whatever part was asked for: for a debugger
    /// that tells more than it was asked, or what is no list of frames.
    pub fn answer_frames_with(&self, body: Value) {
        self.behavior.lock().frames_body = Some(body);
    }

    /// Makes the debuggers that answer by themselves hold back the answer to the next request for frames, and only to that one. It is `body`, and comes
    /// when the test calls [`FakeDebuggedProgram::answer_late`]. Every other request is answered meanwhile.
    pub fn hold_next_frames(&self, body: Value) {
        self.behavior.lock().late_frames_body = Some(body);
    }

    /// Makes the debuggers that answer by themselves list `variables` for the set with the number `set`, each as the protocol writes a variable. The
    /// set with the number one is that of the local variables, the one scope such a debugger has unless [`Self::set_scopes`] gives it others. Until a test
    /// says so every set is empty.
    pub fn set_variables(&self, set: u32, variables: Vec<Value>) {
        self.behavior.lock().variables.insert(set, variables);
    }

    /// Makes the debuggers that answer by themselves give `expression` the `values`, one each time that it is evaluated, and the last one from then on. Until
    /// a test says so they refuse to evaluate it.
    pub fn set_values(&self, expression: &str, values: &[&str]) {
        self.behavior.lock().values.insert(expression.to_owned(), values.iter().map(|value| (*value).to_owned()).collect());
    }

    /// Makes the debuggers that answer by themselves run `expression` as a call without a result.
    pub fn set_no_value(&self, expression: &str) {
        self.set_values(expression, &[NO_VALUE]);
    }

    /// Makes the debuggers that answer by themselves say that the members of the value of `expression` are the set with the number `set`, whose variables
    /// [`Self::set_variables`] gives. Until a test says so a value has none.
    pub fn set_value_members(&self, expression: &str, set: u32) {
        self.behavior.lock().value_sets.insert(expression.to_owned(), set);
    }

    /// Makes the debuggers that answer by themselves hold back the answer to the next request to evaluate `expression`, and only to that one. It is `value`,
    /// and comes when the test calls [`FakeDebuggedProgram::answer_late`]. Every other request is answered meanwhile.
    pub fn hold_next_value(&self, expression: &str, value: &str) {
        self.behavior.lock().late_values.insert(expression.to_owned(), value.to_owned());
    }

    /// Makes the debuggers that answer by themselves tell a scope of every frame for each of `sets`, in that order, whose variables are the set with that
    /// number. Zero stands for a scope without variables.
    pub fn set_scopes(&self, sets: Vec<u32>) {
        self.behavior.lock().scopes = Some(sets);
    }

    /// Makes the debuggers that answer by themselves answer every request about the set with the number `set` with `body` as it is, whatever part was
    /// asked for: for a debugger that tells more than it was asked, or what is no list of variables.
    pub fn answer_set_with(&self, set: u32, body: Value) {
        self.behavior.lock().set_bodies.insert(set, body);
    }

    /// Makes the debuggers that answer by themselves hold back the answer to the next request about the set with the number `set`, and only to that one.
    /// It is `body`, and comes when the test calls [`FakeDebuggedProgram::answer_late`]. Every other request is answered meanwhile.
    pub fn hold_next_answer(&self, set: u32, body: Value) {
        self.behavior.lock().late_bodies.insert(set, body);
    }

    /// Makes the debuggers that answer by themselves say that their thread is paused at `exception`, as the protocol writes the answer about an
    /// exception. Until a test says so they refuse to tell of one, because there is none.
    pub fn set_exception(&self, exception: Value) {
        self.behavior.lock().exception = Some(exception);
    }

    /// Makes the debuggers that answer by themselves leave every request with the command `command` without an answer.
    pub fn leave_unanswered(&self, command: &str) {
        self.behavior.lock().unanswered.insert(command.to_owned());
    }

    /// Returns the program of the next debugger that answers by itself, waiting for the start if it has not happened
    /// yet; `None` when none starts in time.
    pub fn next_program(&self) -> Option<FakeDebuggedProgram> {
        self.programs.recv_timeout(self.wait_limit).ok()
    }

    /// Returns how many debuggers of this fake were started so far, without waiting for one, so that a test can tell that
    /// none was.
    pub fn start_count(&self) -> usize {
        self.behavior.lock().start_count
    }

    /// Returns the next debugger a client started, waiting for the start if it has not happened yet; `None` when none
    /// starts in time.
    pub fn next_start(&self) -> Option<FakeAdapterProcess> {
        self.started.recv_timeout(self.wait_limit).ok()
    }

    /// Returns the next of `events`, waiting for it if it has not happened yet; `None` when the events end or none comes
    /// in time.
    pub fn next_event(&self, events: &EventReceiver<DebugAdapterEvent>) -> Option<DebugAdapterEvent> {
        self.wait_for(events.recv()).and_then(Result::ok)
    }

    /// Polls `future` on the calling thread until it is ready and returns its output; `None` when it is not ready in
    /// time.
    pub fn wait_for<Output>(&self, future: impl Future<Output = Output>) -> Option<Output> {
        let mut future = pin!(future);
        let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
        let mut context = Context::from_waker(&waker);
        let deadline = Instant::now() + self.wait_limit;
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
                return Some(output);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            thread::park_timeout(remaining);
        }
    }

    /// Looks every few milliseconds whether `is_met` holds, and returns whether it came to hold in time. This is for what a client tells only when it is
    /// asked, such as that its debugger is gone.
    pub fn wait_until(&self, is_met: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + self.wait_limit;
        loop {
            if is_met() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(LOOK_INTERVAL);
        }
    }
}

impl FakeDebugAdapter {
    /// Returns what a connect function needs to start a debugger of this fake.
    fn starts(&self) -> Starts {
        Starts {
            started_sender: self.started_sender.clone(),
            programs_sender: self.programs_sender.clone(),
            behavior: Arc::clone(&self.behavior),
            wait_limit: self.wait_limit,
        }
    }
}

impl Default for FakeDebugAdapter {
    fn default() -> Self {
        let (started_sender, started) = mpsc::channel();
        let (programs_sender, programs) = mpsc::channel();
        Self { started_sender, started, programs_sender, programs, behavior: Arc::default(), wait_limit: DEFAULT_WAIT_LIMIT }
    }
}

/// What a connect function needs to start a debugger of a [`FakeDebugAdapter`].
#[derive(Clone)]
struct Starts {
    /// Where a debugger that the test plays goes.
    started_sender: Sender<FakeAdapterProcess>,
    /// Where the program of a debugger that answers by itself goes.
    programs_sender: Sender<FakeDebuggedProgram>,
    /// How the fake's debuggers behave.
    behavior: Arc<Mutex<FakeBehavior>>,
    /// How long to wait for something a client should do.
    wait_limit: Duration,
}

/// A message that a client wrote to a [`FakeAdapterProcess`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceivedMessage {
    /// A request.
    Request {
        /// The sequence number the client gave the request.
        sequence: u64,
        /// The request.
        request: AdapterRequest,
    },
    /// The client's refusal of a request that the debugger made.
    Refusal {
        /// The sequence number of the debugger's request.
        request_sequence: u64,
        /// The command of the debugger's request.
        command: String,
    },
}

/// The debugger a client started, as the test plays it. Dropping it, or calling [`FakeAdapterProcess::exit`], makes the
/// debugger exit: the client's reads end.
pub struct FakeAdapterProcess {
    /// Where the debugger's messages to the client go.
    writer: PipeWriter,
    /// The client's messages, decoded on a thread of their own, and what the test tells a debugger that answers by
    /// itself. The client's messages end when the client closes its end of the pipe, or writes something that is not a
    /// message to a debugger.
    messages: Receiver<Served>,
    /// Every message the test has received from the client so far, oldest first.
    received: Vec<ReceivedMessage>,
    /// The sequence number of the debugger's next message.
    next_sequence: u64,
    /// How long to wait for the client's messages before reporting that they did not come.
    wait_limit: Duration,
}

impl FakeAdapterProcess {
    /// Answers the client's request `sequence` for `command` with `body`, as a debugger that did what was asked.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn respond(&mut self, sequence: u64, command: &str, body: &Value) -> io::Result<()> {
        self.send_message(&json!({"type": "response", "request_seq": sequence, "success": true, "command": command, "body": body}))
    }

    /// Answers the client's request `sequence` for `command` with a refusal that says `message`.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn refuse(&mut self, sequence: u64, command: &str, message: &str) -> io::Result<()> {
        self.send_message(&json!({"type": "response", "request_seq": sequence, "success": false, "command": command, "message": message}))
    }

    /// Sends the event that the protocol names `event`, with `body`.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn send_event(&mut self, event: &str, body: &Value) -> io::Result<()> {
        self.send_message(&json!({"type": "event", "event": event, "body": body}))
    }

    /// Sends `message` behind its header, after giving it the debugger's next sequence number.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn send_message(&mut self, message: &Value) -> io::Result<()> {
        let mut numbered = message.clone();
        if let Some(fields) = numbered.as_object_mut() {
            fields.insert("seq".to_owned(), Value::from(self.next_sequence));
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let body = serde_json::to_vec(&numbered).map_err(io::Error::other)?;
        write_adapter_message(&mut self.writer, &body).map_err(io::Error::other)
    }

    /// Sends `bytes` to the client as they are, for output that no well-behaved debugger writes.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn send_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    /// Returns the client's next message, waiting for it if it has not been written yet; `None` when the client closed
    /// the connection or wrote nothing in time.
    pub fn receive(&mut self) -> Option<ReceivedMessage> {
        loop {
            match self.messages.recv_timeout(self.wait_limit).ok()? {
                Served::Message(message) => {
                    self.received.push(message.clone());
                    return Some(message);
                }
                Served::Directive(_) => {}
                Served::Closed => return None,
            }
        }
    }

    /// Returns what comes next for a debugger that answers by itself: a message of the client or a word of the test,
    /// waiting for it without a limit; `None` when neither can come any more.
    pub(crate) fn next_served(&mut self) -> Option<Served> {
        let served = self.messages.recv().ok()?;
        if let Served::Message(message) = &served {
            self.received.push(message.clone());
        }
        Some(served)
    }

    /// Returns the client's next message if it is a request, with its sequence number, waiting as [`Self::receive`] does.
    pub fn receive_request(&mut self) -> Option<(u64, AdapterRequest)> {
        match self.receive()? {
            ReceivedMessage::Request { sequence, request } => Some((sequence, request)),
            ReceivedMessage::Refusal { .. } => None,
        }
    }

    /// Returns every message received so far, oldest first.
    pub fn received(&self) -> &[ReceivedMessage] {
        &self.received
    }

    /// Receives the client's messages until it closes the connection, and returns whether it did in time.
    pub fn wait_until_closed(&mut self) -> bool {
        loop {
            match self.messages.recv_timeout(self.wait_limit) {
                Ok(Served::Message(message)) => self.received.push(message),
                Ok(Served::Directive(_)) => {}
                Ok(Served::Closed) | Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    /// Makes the debugger exit: the client's reads end.
    pub fn exit(self) {
        drop(self);
    }
}

impl fmt::Debug for FakeAdapterProcess {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FakeAdapterProcess").field("received", &self.received).finish_non_exhaustive()
    }
}

/// Wakes the thread that waits in [`FakeDebugAdapter::wait_for`].
struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Starts a debugger of the fake as `starts` say: delivers its test side, or its program when it answers by itself, and
/// returns the client's side.
fn connect(starts: &Starts) -> Result<AdapterConnection, DebugAdapterError> {
    let is_answering = {
        let mut behavior = starts.behavior.lock();
        if mem::take(&mut behavior.is_next_start_failing) {
            return Err(DebugAdapterError::StartFailed { reason: "the fake debugger was told to fail this start".to_owned() });
        }
        behavior.start_count = behavior.start_count.saturating_add(1);
        behavior.is_answering
    };
    let start_failed = |error: io::Error| DebugAdapterError::StartFailed { reason: error.to_string() };
    let (client_reader, adapter_writer) = io::pipe().map_err(start_failed)?;
    let (adapter_reader, client_writer) = io::pipe().map_err(start_failed)?;
    let (message_sender, messages) = mpsc::channel();
    let directives = message_sender.clone();
    thread::spawn(move || read_client_messages(adapter_reader, &message_sender));
    let process = FakeAdapterProcess { writer: adapter_writer, messages, received: Vec::new(), next_sequence: 1, wait_limit: starts.wait_limit };
    let not_taken = || DebugAdapterError::StartFailed { reason: "the test no longer takes started debuggers".to_owned() };
    if is_answering {
        let requests = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let program = FakeDebuggedProgram::new(directives, Arc::clone(&requests), starts.wait_limit);
        let behavior = Arc::clone(&starts.behavior);
        thread::spawn(move || serve(process, &behavior, &requests));
        starts.programs_sender.send(program).map_err(|_| not_taken())?;
    } else {
        starts.started_sender.send(process).map_err(|_| not_taken())?;
    }
    Ok(AdapterConnection { reader: Box::new(BufReader::new(client_reader)), writer: Box::new(client_writer), process: None })
}

/// Decodes what the client writes to `reader` and sends each message on, until the client closes its end or writes
/// something that is not a message to a debugger; then says that the client's messages ended.
fn read_client_messages(reader: PipeReader, messages: &Sender<Served>) {
    let mut reader = BufReader::new(reader);
    while let Ok(Some(body)) = read_adapter_message(&mut reader) {
        let Some(message) = serde_json::from_slice::<Value>(&body).ok().and_then(received_message) else { break };
        if messages.send(Served::Message(message)).is_err() {
            return;
        }
    }
    if messages.send(Served::Closed).is_err() {
        tracing::trace!("nobody plays the fake debugger any more");
    }
}

/// Returns what the client's message `message` is; `None` when it is neither a request nor a refusal.
fn received_message(mut message: Value) -> Option<ReceivedMessage> {
    let fields = message.as_object_mut()?;
    let sequence = fields.remove("seq")?.as_u64()?;
    match fields.remove("type")?.as_str()? {
        "request" => Some(ReceivedMessage::Request { sequence, request: serde_json::from_value(message).ok()? }),
        "response" => {
            let request_sequence = fields.get("request_seq")?.as_u64()?;
            let command = fields.get("command")?.as_str()?.to_owned();
            (fields.get("success")? == &Value::Bool(false)).then_some(ReceivedMessage::Refusal { request_sequence, command })
        }
        _ => None,
    }
}
