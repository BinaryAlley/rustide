//! The [`DebugAdapterClient`] type.

use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, Write},
    sync::{
        Arc, Weak,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender, WeakSender};
use parking_lot::Mutex;
use rustide_platform::ProcessTree;

use crate::{
    AdapterConnection, AdapterRequest, AdapterResponse, DebugAdapterError, DebugAdapterEvent, DebugAdapterLaunchOptions, LeftOutEvent, MAXIMUM_MESSAGE_LENGTH,
    MessageFromAdapter, PendingAdapterResponse,
    adapter_connection::{end_adapter, end_adapter_alone},
    encode_refusal, encode_request,
    held_breakpoint_error::HeldBreakpointError,
    incoming_message::IncomingMessage,
    long_message::LongMessage,
    message_codec::{decode_shallow_message, read_incoming_message},
    nesting::MAXIMUM_DEPTH,
    pending_adapter_response::AdapterResponseSender,
    write_adapter_message,
};

/// How long a request may stay without an answer before the debugger counts as not answering, and how long the debugger may take to take one message
/// (DEBUGRUN-026).
pub const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(20);

/// How long the debugger's process may take to start before the start is given up (DEBUGRUN-026).
pub const START_TIME_LIMIT: Duration = Duration::from_mins(1);

/// The connection to one debugger, for one debugging session. Clones share the debugger.
///
/// The debugger is started on a background thread as soon as the client is made; no method blocks. Requests are written
/// in the order they are given and matched to their answers by their sequence numbers, so any number can wait at once;
/// dropping a [`PendingAdapterResponse`] before it is ready cancels its request at the debugger (DEBUGRUN-027).
///
/// The debugger stops once, and is never started again (DEBUGRUN-026): when it cannot be started or does not start within
/// [`START_TIME_LIMIT`], when its process ends or its streams break, when it sends something that is not a message of the
/// protocol as this crate knows it, when a request waits longer than the time limit for its answer, when
/// [`DebugAdapterClient::stop`] is called, or when the last clone is dropped. Its process is ended by force then with
/// everything it started, or alone when it has detached from the program before ([`AdapterRequest::Disconnect`],
/// DEBUGRUN-161), every waiting request fails with [`DebugAdapterError::AdapterStopped`], one
/// [`DebugAdapterEvent::AdapterStopped`] is sent, and later requests fail at once. The client's writer thread then waits
/// until the debugger's process is gone, so that nothing is left of it (DEBUGRUN-029);
/// [`DebugAdapterClient::is_debugger_gone`] tells when.
///
/// The time of a request counts from when it is written, and anew from each answer to a request that was written before it,
/// a cancelled one too, because the debugger works on one after the other.
///
/// A message of more than [`MAXIMUM_MESSAGE_LENGTH`] is read past without being kept, up to 1 GiB. An answer of that length
/// fails its request with [`DebugAdapterError::MessageTooLarge`], and an event is sent as [`DebugAdapterEvent::MessageLeftOut`].
/// While such a message arrives, the time of every request that waits counts anew from each piece. A message whose lists and objects lie more than 128 deep in
/// each other is taken in the same way, with [`DebugAdapterError::MessageNestedTooDeeply`] and [`DebugAdapterEvent::DeepMessageLeftOut`].
///
/// What the debugger could not evaluate of a breakpoint it tells twice, as text on the error stream and as a change of the breakpoint; only the second is
/// reported (BREAKPOINT-083). A program that writes such text itself keeps it: it is reported with the next event, or after a moment without one.
#[derive(Debug, Clone)]
pub struct DebugAdapterClient {
    /// The queue of messages to write, which the writer thread empties; the thread ends when every clone is dropped.
    outgoing: Sender<Outgoing>,
    /// What the client knows about the debugger, shared with its threads.
    state: Arc<Mutex<ClientState>>,
    /// Where the client's events arrive.
    events: Receiver<DebugAdapterEvent>,
}

/// What a [`DebugAdapterClient`] knows about its debugger, shared between the client's clones and threads.
#[derive(Debug)]
struct ClientState {
    /// The next message's sequence number.
    next_sequence: u64,
    /// The requests waiting for their answer, by their sequence numbers.
    waiting: HashMap<u64, WaitingRequest>,
    /// The sequence numbers of the cancelled requests that the debugger has not answered: it may still work on one of them.
    cancelled: HashSet<u64>,
    /// The debugger's process, from its start until the writer thread takes it to wait until it is gone.
    process: Option<ProcessTree>,
    /// The sequence number of the last request to detach from the program.
    detaching: Option<u64>,
    /// Whether the debugger has detached from the program, so that the program is not ended with it.
    has_let_program_go: bool,
    /// Whether nothing is left of the debugger: it stopped, and its process, if it is one, is gone.
    is_gone: bool,
    /// Why the debugger stopped, once it did.
    stop_reason: Option<String>,
    /// What the writer thread is busy with; `None` while it waits for the next message.
    writer_step: Option<WriterStep>,
    /// How long the debugger's process may take to start.
    start_time_limit: Duration,
    /// How long a request may wait for its answer, and how long writing one message may take.
    answer_time_limit: Duration,
    /// Where the client's events go.
    events: Sender<DebugAdapterEvent>,
    /// Text that is reported only when the next event does not tell the same.
    held_error: Option<HeldBreakpointError>,
    /// Wakes the thread that watches the time limits, when a time begins to count or the debugger stops.
    time_limit_watch: mpsc::Sender<()>,
    /// The queue of the writer thread, to tell it that the debugger stopped.
    outgoing: WeakSender<Outgoing>,
}

impl ClientState {
    /// Returns when the first of the times that count now is over; `None` while none does.
    fn earliest_deadline(&self) -> Option<Instant> {
        let writer_deadline = self.writer_step.as_ref().map(|step| step.deadline);
        let held_deadline = self.held_error.as_ref().map(HeldBreakpointError::deadline);
        self.waiting.values().filter_map(|waiting| waiting.deadline).chain(writer_deadline).chain(held_deadline).min()
    }

    /// Reports `event` to the listeners, after the text that was held for it when that says something else.
    fn report(&mut self, event: DebugAdapterEvent) {
        if let Some(held) = self.held_error.take_if(|held| !held.is_told_by(&event)) {
            self.send(held.into_event());
        }
        match HeldBreakpointError::of(event, Instant::now()) {
            Ok(held) => {
                self.held_error = Some(held);
                self.wake_time_limit_watch();
            }
            Err(other) => {
                self.held_error = None;
                self.send(other);
            }
        }
    }

    /// Reports the text that is held when it has waited long enough at `now` for an event that tells the same.
    fn report_waited(&mut self, now: Instant) {
        if let Some(held) = self.held_error.take_if(|held| held.deadline() <= now) {
            self.send(held.into_event());
        }
    }

    /// Sends `event` to the listeners.
    fn send(&self, event: DebugAdapterEvent) {
        if self.events.try_send(event).is_err() {
            tracing::debug!("nobody listens to the debugger's events");
        }
    }

    /// Returns what the debugger did not do in time, as the reason to give it up; `None` when no time is over at `now`.
    fn overdue(&self, now: Instant) -> Option<String> {
        if let Some(step) = self.writer_step.as_ref().filter(|step| step.deadline <= now) {
            return Some(match step.activity {
                WriterActivity::Starting => format!("the debugger did not start within {:?}", self.start_time_limit),
                WriterActivity::Writing { command: Some(command) } => {
                    format!("the debugger did not take the request {command} within {:?}", self.answer_time_limit)
                }
                WriterActivity::Writing { command: None } => format!("the debugger did not take a message within {:?}", self.answer_time_limit),
            });
        }
        let unanswered = self.waiting.values().find(|waiting| waiting.deadline.is_some_and(|deadline| deadline <= now))?;
        Some(format!("no answer to the request {} within {:?}", unanswered.command, self.answer_time_limit))
    }

    /// Notes that the writer thread begins to write a message: the request `command`, or `None` for one that is no request.
    fn begin_writing(&mut self, command: Option<&'static str>) {
        self.writer_step = Some(WriterStep { activity: WriterActivity::Writing { command }, deadline: Instant::now() + self.answer_time_limit });
        self.wake_time_limit_watch();
    }

    /// Notes that the message `sequence` is written: if it is a request that still waits, the time for its answer begins.
    fn finish_writing(&mut self, sequence: u64) {
        self.writer_step = None;
        if let Some(waiting) = self.waiting.get_mut(&sequence) {
            waiting.deadline = Some(Instant::now() + self.answer_time_limit);
            self.wake_time_limit_watch();
        }
    }

    /// Takes the request `sequence`, which was answered; `None` when it does not wait. The debugger works on one request after the other, so the time of
    /// those that were written after this one begins anew, also when this one was cancelled and is answered all the same (DEBUGRUN-026).
    fn take_answered(&mut self, sequence: u64) -> Option<WaitingRequest> {
        let answered = self.waiting.remove(&sequence);
        if answered.is_none() && !self.cancelled.remove(&sequence) {
            return None;
        }
        self.renew_deadlines(|later_sequence| later_sequence > sequence);
        answered
    }

    /// Lets the time begin anew for the requests that wait for their answer and whose sequence number `is_renewed` holds for.
    fn renew_deadlines(&mut self, is_renewed: impl Fn(u64) -> bool) {
        let deadline = Instant::now() + self.answer_time_limit;
        for (_, waiting) in self.waiting.iter_mut().filter(|(sequence, waiting)| is_renewed(**sequence) && waiting.deadline.is_some()) {
            waiting.deadline = Some(deadline);
        }
    }

    /// Lets the thread that watches the time limits look again.
    fn wake_time_limit_watch(&self) {
        if self.time_limit_watch.send(()).is_err() {
            tracing::debug!("nothing watches the time limits of the debugger");
        }
    }
}

/// Something the writer thread does that the debugger can hold up.
#[derive(Debug)]
struct WriterStep {
    /// What the thread does.
    activity: WriterActivity,
    /// When the debugger is given up if the thread is still at it.
    deadline: Instant,
}

/// What the writer thread does in a [`WriterStep`].
#[derive(Debug)]
enum WriterActivity {
    /// It starts the debugger's process.
    Starting,
    /// It writes a message, which the debugger has to take.
    Writing {
        /// The command of the request that is written; `None` for a message that is no request.
        command: Option<&'static str>,
    },
}

/// A request that waits for its answer.
#[derive(Debug)]
struct WaitingRequest {
    /// The request's command, as the protocol names it.
    command: &'static str,
    /// Where the answer goes.
    sender: AdapterResponseSender,
    /// When the debugger counts as not answering; `None` until the request is written.
    deadline: Option<Instant>,
}

/// A message queued for the writer thread.
#[derive(Debug)]
enum Outgoing {
    /// A request, with its sequence number.
    Request(u64, AdapterRequest),
    /// The refusal, with its sequence number, of the debugger's request with the given sequence number and command.
    Refusal(u64, u64, String),
    /// The debugger stopped: nothing more is written.
    Close,
}

impl DebugAdapterClient {
    /// Creates a client that starts the debugger as `options` describe.
    pub fn start(options: DebugAdapterLaunchOptions) -> Self {
        Self::with_connection(move || options.spawn(), ANSWER_TIME_LIMIT)
    }

    /// Creates a client that gets its debugger from `connect`, which is called once, on the client's background thread, and lets each request wait
    /// `answer_time_limit` for its answer.
    pub fn with_connection(connect: impl FnOnce() -> Result<AdapterConnection, DebugAdapterError> + Send + 'static, answer_time_limit: Duration) -> Self {
        let (outgoing, queue) = async_channel::unbounded();
        let (event_sender, events) = async_channel::unbounded();
        let (time_limit_watch, woken) = mpsc::channel();
        let state = Arc::new(Mutex::new(ClientState {
            next_sequence: 1,
            waiting: HashMap::new(),
            cancelled: HashSet::new(),
            process: None,
            detaching: None,
            has_let_program_go: false,
            is_gone: false,
            stop_reason: None,
            writer_step: Some(WriterStep { activity: WriterActivity::Starting, deadline: Instant::now() + START_TIME_LIMIT }),
            start_time_limit: START_TIME_LIMIT,
            answer_time_limit,
            events: event_sender,
            held_error: None,
            time_limit_watch,
            outgoing: outgoing.downgrade(),
        }));
        let writer_state = Arc::clone(&state);
        let written = thread::Builder::new().name("debug adapter writer".to_owned()).spawn(move || write_messages(&queue, &writer_state, connect));
        if let Err(error) = written {
            stopped(&state, &format!("cannot start the debugger's writer thread: {error}"));
            // The writer thread is what starts the debugger, so there is none.
            state.lock().is_gone = true;
        }
        let watched_state = Arc::downgrade(&state);
        let watched = thread::Builder::new().name("debug adapter time limit".to_owned()).spawn(move || watch_time_limit(&watched_state, &woken));
        if let Err(error) = watched {
            stopped(&state, &format!("cannot start the thread that watches the debugger's answers: {error}"));
        }
        Self { outgoing, state, events }
    }

    /// Returns the receiver of the client's events. Clones of the receiver share the events: each is received once.
    pub fn events(&self) -> Receiver<DebugAdapterEvent> {
        self.events.clone()
    }

    /// Sends `request` to the debugger and returns its pending response.
    ///
    /// Every request goes through here, so this is where a text that would end the debugger when it is evaluated is held back (DEBUGRUN-151): its request is
    /// not sent and fails with [`DebugAdapterError::RequestRefused`], as if the debugger had refused it.
    pub fn request(&self, request: AdapterRequest) -> PendingAdapterResponse {
        let command = request.command();
        let checked = request.check_evaluated_texts();
        let mut state = self.state.lock();
        let sequence = take_sequence(&mut state);
        let (pending, sender) = PendingAdapterResponse::new(sequence, self.cancellation(sequence));
        if let Some(reason) = &state.stop_reason {
            sender.fail(DebugAdapterError::AdapterStopped { reason: reason.clone() });
            return pending;
        }
        if let Err(error) = checked {
            sender.fail(DebugAdapterError::RequestRefused { command: command.to_owned(), message: format!("Not sent to the debugger: {error}.") });
            return pending;
        }
        if matches!(request, AdapterRequest::Disconnect { should_end_program: false }) {
            state.detaching = Some(sequence);
        }
        state.waiting.insert(sequence, WaitingRequest { command, sender, deadline: None });
        drop(state);
        if self.outgoing.try_send(Outgoing::Request(sequence, request)).is_err() {
            tracing::debug!("a request to the debugger was dropped because the client is stopping");
        }
        pending
    }

    /// Cancels the request that was sent as `sequence`, if it still waits: its pending response fails with [`DebugAdapterError::RequestCancelled`], and the
    /// debugger is told before anything that is sent after this call (DEBUGRUN-027). Returns whether it still waited.
    ///
    /// Dropping the pending response cancels the request as well, but only when whoever waits for it comes to that.
    pub fn cancel(&self, sequence: u64) -> bool {
        let Some(withdrawn) = withdraw(&self.state, &self.outgoing, sequence) else { return false };
        withdrawn.sender.fail(DebugAdapterError::RequestCancelled);
        true
    }

    /// Lets each request wait `answer_time_limit` for its answer from now on. A request that is written already, and a message that is being written, gets
    /// that long from this moment.
    ///
    /// This is for tests only: in Rustide itself the limit of a client never changes. A test that needs a debugger that is too slow shortens the limit once
    /// everything that the debugger is to answer has been answered, so that no answer has to be faster than a short limit, which a busy machine does not
    /// promise.
    #[cfg(any(test, feature = "fixtures"))]
    pub fn set_answer_time_limit(&self, answer_time_limit: Duration) {
        let mut state = self.state.lock();
        state.answer_time_limit = answer_time_limit;
        let deadline = Instant::now() + answer_time_limit;
        for waiting in state.waiting.values_mut().filter(|waiting| waiting.deadline.is_some()) {
            waiting.deadline = Some(deadline);
        }
        if let Some(step) = state.writer_step.as_mut().filter(|step| matches!(step.activity, WriterActivity::Writing { .. })) {
            step.deadline = deadline;
        }
        state.wake_time_limit_watch();
    }

    /// Lets the start of the debugger's process, if it still goes on, take `start_time_limit` from this moment. This is for tests only, as
    /// [`DebugAdapterClient::set_answer_time_limit`] is.
    #[cfg(any(test, feature = "fixtures"))]
    pub fn set_start_time_limit(&self, start_time_limit: Duration) {
        let mut state = self.state.lock();
        state.start_time_limit = start_time_limit;
        if let Some(step) = state.writer_step.as_mut().filter(|step| matches!(step.activity, WriterActivity::Starting)) {
            step.deadline = Instant::now() + start_time_limit;
        }
        state.wake_time_limit_watch();
    }

    /// Ends the debugger and everything it started, the debugged program too unless [`Self::has_let_program_go`] holds, by force and without waiting until they
    /// are gone. Requests that wait fail, and later ones fail at once.
    pub fn stop(&self) {
        stopped(&self.state, "the debugging session was ended");
    }

    /// Returns whether nothing is left of the debugger: it stopped, and its process, if it is one, is gone (DEBUGRUN-029).
    ///
    /// This comes a moment after the stop, not with it: the client's writer thread waits for the process that was ended, so that the operating system
    /// keeps nothing of it for Rustide, and no caller has to wait. What the debugger started, such as the debugged program, is ended by force with the
    /// debugger, but only the debugger's own process is waited for. This stays `false` when the operating system cannot tell how the process ended.
    pub fn is_debugger_gone(&self) -> bool {
        self.state.lock().is_gone
    }

    /// Returns whether the debugger has answered that it detached from the program ([`AdapterRequest::Disconnect`]). The program runs on then when the debugger
    /// ends (DEBUGRUN-161). This holds from before the answer can be read.
    pub fn has_let_program_go(&self) -> bool {
        self.state.lock().has_let_program_go
    }

    /// Returns what cancels the request that was sent as `sequence`, if it still waits then: it waits no longer, and the debugger is told.
    fn cancellation(&self, sequence: u64) -> Box<dyn FnOnce() + Send> {
        let outgoing = self.outgoing.downgrade();
        let state = Arc::downgrade(&self.state);
        Box::new(move || {
            if let (Some(state), Some(outgoing)) = (state.upgrade(), outgoing.upgrade()) {
                withdraw(&state, &outgoing, sequence);
            }
        })
    }
}

/// Lets the request that was sent as `sequence` wait no longer, tells the debugger so through `outgoing`, and returns the request; `None` when it did not wait
/// any more, and then the debugger is told nothing.
fn withdraw(state: &Mutex<ClientState>, outgoing: &Sender<Outgoing>, sequence: u64) -> Option<WaitingRequest> {
    let (withdrawn, cancellation_sequence) = {
        let mut current = state.lock();
        let withdrawn = current.waiting.remove(&sequence)?;
        current.cancelled.insert(sequence);
        (withdrawn, take_sequence(&mut current))
    };
    if outgoing.try_send(Outgoing::Request(cancellation_sequence, AdapterRequest::Cancel { request_id: sequence })).is_err() {
        tracing::debug!("a cancellation was dropped because the client is stopping");
    }
    Some(withdrawn)
}

/// Returns the sequence number of the next message, and counts on.
const fn take_sequence(state: &mut ClientState) -> u64 {
    let sequence = state.next_sequence;
    state.next_sequence = state.next_sequence.saturating_add(1);
    sequence
}

/// The writer thread: starts the debugger with `connect`, then writes each queued message to it, until the debugger
/// stops or every clone of the client is dropped; then stops the debugger and waits until its process is gone.
fn write_messages(queue: &Receiver<Outgoing>, state: &Arc<Mutex<ClientState>>, connect: impl FnOnce() -> Result<AdapterConnection, DebugAdapterError>) {
    if let Some(mut writer) = start_adapter(state, connect) {
        while let Ok(outgoing) = queue.recv_blocking() {
            let (sequence, command, body) = match &outgoing {
                Outgoing::Request(sequence, request) => (*sequence, Some(request.command()), encode_request(*sequence, request)),
                Outgoing::Refusal(sequence, request_sequence, command) => (*sequence, None, encode_refusal(*sequence, *request_sequence, command)),
                Outgoing::Close => break,
            };
            state.lock().begin_writing(command);
            if let Err(error) = body.and_then(|body| write_adapter_message(&mut writer, &body)) {
                stopped(state, &error.to_string());
                break;
            }
            state.lock().finish_writing(sequence);
        }
    }
    stopped(state, "the debugging session was ended");
    wait_until_gone(state);
}

/// The last step of the writer thread, once the debugger stopped: waits until the debugger's process, which was ended, is gone, so that the operating
/// system keeps nothing of it for Rustide, and notes that it is (DEBUGRUN-029). Nothing is to wait for when the debugger is no process or never came.
fn wait_until_gone(state: &Mutex<ClientState>) {
    let process = state.lock().process.take();
    if let Some(Err(error)) = process.as_ref().map(ProcessTree::wait) {
        tracing::warn!(%error, "cannot tell whether the debugger's process is gone");
        return;
    }
    state.lock().is_gone = true;
}

/// Starts the debugger with `connect` and its reader thread; returns where to write, or `None` when the debugger stopped
/// before it could be used. The debugger's process is in `state` either way, for the writer thread to wait for.
fn start_adapter(state: &Arc<Mutex<ClientState>>, connect: impl FnOnce() -> Result<AdapterConnection, DebugAdapterError>) -> Option<Box<dyn Write + Send>> {
    let connection = match connect() {
        Ok(connection) => connection,
        Err(error) => {
            stopped(state, &error.to_string());
            return None;
        }
    };
    {
        let mut current = state.lock();
        current.process = connection.process;
        current.writer_step = None;
        if current.stop_reason.is_some() {
            // The debugger was stopped while it was being started, so nothing ended this process yet.
            end_adapter(current.process.as_ref());
            return None;
        }
    }
    let reader_state = Arc::clone(state);
    let reader = connection.reader;
    let read = thread::Builder::new().name("debug adapter reader".to_owned()).spawn(move || read_messages(reader, &reader_state));
    if let Err(error) = read {
        stopped(state, &format!("cannot start the debugger's reader thread: {error}"));
        return None;
    }
    Some(connection.writer)
}

/// The reader thread: hands each answer to its request and each event to the listeners, until the debugger stops.
fn read_messages(mut reader: Box<dyn BufRead + Send>, state: &Mutex<ClientState>) {
    loop {
        // The state is locked for a moment after each piece of a long message, never while the reader waits for the next one.
        let handled = match read_incoming_message(&mut reader, || state.lock().renew_deadlines(|_| true)) {
            Ok(Some(IncomingMessage::Kept(body))) => decode_shallow_message(&body).and_then(|message| handle_message(message, state)),
            Ok(Some(IncomingMessage::PassedOver { message, length })) => {
                let failure = DebugAdapterError::MessageTooLarge { length, maximum: MAXIMUM_MESSAGE_LENGTH };
                handle_unread_message(message, failure, |event| DebugAdapterEvent::MessageLeftOut { length, event }, state);
                Ok(())
            }
            Ok(Some(IncomingMessage::NestedTooDeeply(message))) => {
                let failure = DebugAdapterError::MessageNestedTooDeeply { maximum: MAXIMUM_DEPTH };
                handle_unread_message(message, failure, |event| DebugAdapterEvent::DeepMessageLeftOut { event }, state);
                Ok(())
            }
            Ok(None) => Err(DebugAdapterError::ConnectionFailed { reason: "the debugger's process ended".to_owned() }),
            Err(error) => Err(error),
        };
        if let Err(error) = handled {
            stopped(state, &error.to_string());
            return;
        }
    }
}

/// Takes one message of the debugger into account: answers the request it belongs to, reports the event it is, or
/// refuses what the debugger asks.
fn handle_message(message: MessageFromAdapter, state: &Mutex<ClientState>) -> Result<(), DebugAdapterError> {
    match message {
        MessageFromAdapter::Response { request_seq, success, message, body, .. } => {
            let answered = {
                let mut current = state.lock();
                current.has_let_program_go |= success && current.detaching == Some(request_seq);
                current.take_answered(request_seq)
            };
            let Some(waiting) = answered else {
                tracing::debug!(request_seq, "an answer came for a request that no longer waits");
                return Ok(());
            };
            if !success {
                waiting.sender.fail(DebugAdapterError::RequestRefused { command: waiting.command.to_owned(), message: message.unwrap_or_default() });
                return Ok(());
            }
            match AdapterResponse::decode(waiting.command, body) {
                Ok(response) => waiting.sender.succeed(response),
                Err(error) => {
                    waiting.sender.fail(DebugAdapterError::AdapterStopped { reason: error.to_string() });
                    return Err(error);
                }
            }
        }
        MessageFromAdapter::Event { event, body, .. } => {
            if let Some(event) = DebugAdapterEvent::decode(&event, body)? {
                state.lock().report(event);
            }
        }
        MessageFromAdapter::Request { seq, command, .. } => {
            let mut current = state.lock();
            let refusal = Outgoing::Refusal(take_sequence(&mut current), seq, command);
            if current.outgoing.upgrade().is_some_and(|outgoing| outgoing.try_send(refusal).is_err()) {
                tracing::debug!("a refusal was dropped because the client is stopping");
            }
        }
    }
    Ok(())
}

/// Takes a message into account that was not read because of `failure`: fails the request that it answers with it, or reports what `left_out` makes of an event
/// (DEBUGRUN-026).
fn handle_unread_message(
    message: LongMessage,
    failure: DebugAdapterError,
    left_out: impl FnOnce(LeftOutEvent) -> DebugAdapterEvent,
    state: &Mutex<ClientState>,
) {
    match message {
        LongMessage::Answer { request_sequence } => {
            let Some(waiting) = state.lock().take_answered(request_sequence) else {
                tracing::debug!(request_sequence, %failure, "an answer that was not read came for a request that no longer waits");
                return;
            };
            tracing::warn!(command = waiting.command, %failure, "an answer of the debugger was not read");
            waiting.sender.fail(failure);
        }
        LongMessage::Event { name } => {
            let event = LeftOutEvent::named(name.as_deref());
            tracing::warn!(name = name.unwrap_or_default(), %failure, "an event of the debugger was not read and was left out");
            state.lock().report(left_out(event));
        }
    }
}

/// The thread that watches the time limits: stops the debugger when it took too long to start, to take a message or to
/// answer a request, and reports text that was held long enough. It ends when the debugger stopped or nothing is left of the client.
fn watch_time_limit(state: &Weak<Mutex<ClientState>>, woken: &mpsc::Receiver<()>) {
    loop {
        let earliest_deadline = {
            let Some(state) = state.upgrade() else { return };
            let current = state.lock();
            if current.stop_reason.is_some() {
                return;
            }
            current.earliest_deadline()
        };
        let waited = match earliest_deadline {
            Some(deadline) => woken.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => woken.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match waited {
            Ok(()) => {}
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let Some(state) = state.upgrade() else { return };
                let now = Instant::now();
                let overdue = {
                    let mut current = state.lock();
                    current.report_waited(now);
                    current.overdue(now)
                };
                if let Some(reason) = overdue {
                    stopped(&state, &reason);
                    return;
                }
            }
        }
    }
}

/// Marks the debugger stopped for `reason`, unless it was already: ends its process by force, fails every waiting request and
/// tells the listeners and the client's threads. The process stays in `state` for the writer thread, which waits until it is gone.
fn stopped(state: &Mutex<ClientState>, reason: &str) {
    let mut current = state.lock();
    if current.stop_reason.is_some() {
        return;
    }
    current.stop_reason = Some(reason.to_owned());
    if current.has_let_program_go {
        end_adapter_alone(current.process.as_ref());
    } else {
        end_adapter(current.process.as_ref());
    }
    tracing::info!(reason, "the debugger stopped");
    // The event goes first, so that whoever sees a request fail can already see why.
    current.report(DebugAdapterEvent::AdapterStopped { reason: reason.to_owned() });
    for (_, waiting) in current.waiting.drain() {
        waiting.sender.fail(DebugAdapterError::AdapterStopped { reason: reason.to_owned() });
    }
    current.wake_time_limit_watch();
    if current.outgoing.upgrade().is_some_and(|outgoing| outgoing.try_send(Outgoing::Close).is_err()) {
        tracing::debug!("the debugger's writer thread is gone already");
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_adapter_client.rs"]
mod tests;
