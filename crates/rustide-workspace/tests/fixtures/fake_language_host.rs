//! The [`FakeLanguageHost`] and [`FakeHostProcess`] types.

use std::{
    collections::HashMap,
    env, fmt,
    future::Future,
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Write},
    path::Path,
    pin::pin,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread, ThreadId},
    time::{Duration, Instant},
};

use async_channel::Receiver as EventReceiver;
use parking_lot::Mutex;
use rustide_host_protocol::{DocumentChange, HostReadyNotification, MessageFromHost, MessageToHost, PROTOCOL_VERSION, encode_message_line};
use rustide_text::{TextSnapshot, TextVersion};

use crate::{HostConnection, LanguageHostClient, LanguageHostEvent, WorkspaceError, fixtures::persons_clearance};

/// How long the fake waits for something a client should do before it reports that it did not happen. It only guards
/// against a test hanging, and is generous enough that a correct client always makes it, on a machine that is busy with
/// other work too; no test asserts how long anything takes.
const DEFAULT_WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A language host that the test plays. Each [`LanguageHostClient`] made by [`FakeLanguageHost::client`] connects to it
/// over in-memory pipes, and every host such a client starts arrives as a [`FakeHostProcess`], through which the test
/// sends the host's messages and reads the client's.
#[derive(Debug)]
pub struct FakeLanguageHost {
    /// Where the clients' connect functions deliver the hosts they start.
    started_sender: Sender<FakeHostProcess>,
    /// The hosts the clients started that the test has not taken yet, oldest first.
    started: Receiver<FakeHostProcess>,
    /// How many of the next starts fail, as a host that cannot be started does.
    failing_start_count: Arc<Mutex<usize>>,
    /// How long to wait for something a client should do before reporting that it did not happen.
    wait_limit: Duration,
}

impl FakeLanguageHost {
    /// Returns a client whose every host start connects to this fake.
    pub fn client(&self) -> LanguageHostClient {
        LanguageHostClient::with_connection(self.connector())
    }

    /// Returns a function whose every call starts a host of this fake, for whatever starts hosts other than a
    /// [`LanguageHostClient`], such as a build.
    pub fn connector(&self) -> impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + use<> + 'static {
        let started_sender = self.started_sender.clone();
        let failing_start_count = Arc::clone(&self.failing_start_count);
        let wait_limit = self.wait_limit;
        move || connect(&started_sender, &failing_start_count, wait_limit)
    }

    /// Makes the next `count` starts fail with [`WorkspaceError::HostStartFailed`].
    pub fn fail_next_starts(&self, count: usize) {
        *self.failing_start_count.lock() = count;
    }

    /// Returns the next host a client started, waiting for the start if it has not happened yet; `None` when no host
    /// starts in time.
    pub fn next_start(&self) -> Option<FakeHostProcess> {
        self.started.recv_timeout(self.wait_limit).ok()
    }

    /// Opens a solution that is nowhere on the disk at the host of `client`, and returns that host once it was told of it and speaks with the client; `None`
    /// when that does not happen in time.
    pub fn start_with_workspace(&self, client: &LanguageHostClient) -> Option<FakeHostProcess> {
        let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
        let mut host = self.next_start()?;
        host.send_ready().ok()?;
        host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)))?;
        Some(host)
    }

    /// Returns a host a client started that the test has not taken yet, without waiting.
    pub fn try_next_start(&self) -> Option<FakeHostProcess> {
        self.started.try_recv().ok()
    }

    /// Receives `events` until a [`LanguageHostEvent::Stopped`] and returns it, skipping any other event; `None` when the
    /// events end or no stop comes in time.
    pub fn next_stop(&self, events: &EventReceiver<LanguageHostEvent>) -> Option<LanguageHostEvent> {
        self.wait_for(async {
            loop {
                match events.recv().await {
                    Ok(event @ LanguageHostEvent::Stopped { .. }) => break Some(event),
                    Ok(_) => {}
                    Err(_) => break None,
                }
            }
        })
        .flatten()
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
}

impl Default for FakeLanguageHost {
    fn default() -> Self {
        let (started_sender, started) = mpsc::channel();
        Self { started_sender, started, failing_start_count: Arc::default(), wait_limit: DEFAULT_WAIT_LIMIT }
    }
}

/// One host a client started, as the test plays it. Dropping it, or calling [`FakeHostProcess::exit`], makes the
/// host exit: the client's reads end.
pub struct FakeHostProcess {
    /// Where the host's messages to the client go.
    writer: PipeWriter,
    /// The client's messages, decoded on a thread of their own. The channel closes when the client closes its end of
    /// the pipe, or writes a line that is not a message to the host.
    messages: Receiver<MessageToHost>,
    /// Every message the test has received from the client so far, oldest first.
    received: Vec<MessageToHost>,
    /// How many of them [`FakeHostProcess::told_changes`] has gone through.
    told_count: usize,
    /// The thread the client started this host on.
    connecting_thread: ThreadId,
    /// How long to wait for the client's messages before reporting that they did not come.
    wait_limit: Duration,
}

impl FakeHostProcess {
    /// Sends the ready notification of a host that speaks this build's [`PROTOCOL_VERSION`].
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn send_ready(&mut self) -> io::Result<()> {
        self.send(&MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: PROTOCOL_VERSION }))
    }

    /// Sends `message` to the client, as one line.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the client no longer reads.
    pub fn send(&mut self, message: &MessageFromHost) -> io::Result<()> {
        let line = encode_message_line(message).map_err(io::Error::other)?;
        self.send_bytes(line.as_bytes())
    }

    /// Sends `bytes` to the client as they are, for output that no well-behaved host writes.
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
    pub fn receive(&mut self) -> Option<MessageToHost> {
        let message = self.messages.recv_timeout(self.wait_limit).ok()?;
        self.received.push(message.clone());
        Some(message)
    }

    /// Receives the client's messages until one for which `is_wanted` holds, and returns it; `None` when the client
    /// closed the connection or wrote no such message in time.
    pub fn receive_until(&mut self, is_wanted: impl Fn(&MessageToHost) -> bool) -> Option<MessageToHost> {
        loop {
            let message = self.receive()?;
            if is_wanted(&message) {
                return Some(message);
            }
        }
    }

    /// Returns the client's next message if it has arrived, without waiting, and `None` otherwise.
    pub fn try_receive(&mut self) -> Option<MessageToHost> {
        let message = self.messages.try_recv().ok()?;
        self.received.push(message.clone());
        Some(message)
    }

    /// Returns whether the client has closed the connection by now, without waiting. What it had sent before that is among [`Self::received`].
    pub fn is_closed(&mut self) -> bool {
        loop {
            match self.messages.try_recv() {
                Ok(message) => self.received.push(message),
                Err(TryRecvError::Disconnected) => return true,
                Err(TryRecvError::Empty) => return false,
            }
        }
    }

    /// Returns the paths of each message about changed files that `client` has sent and that no earlier call has returned, oldest first (DIAG-044); `None`
    /// when what it sent does not arrive in time. A document that is opened and closed at once shows that everything before it has arrived.
    pub fn told_changes(&mut self, client: &LanguageHostClient) -> Option<Vec<Vec<String>>> {
        let marker = env::temp_dir().join("the end of what was sent.txt");
        client.open_document(&marker, &TextSnapshot::new("", TextVersion::default()));
        client.close_document(&marker);
        self.receive_until(|message| matches!(message, MessageToHost::DocumentClosedNotification(closed) if Path::new(&closed.path) == marker))?;
        let new = self.received.get(self.told_count..).unwrap_or_default();
        self.told_count = self.received.len();
        let changes = new.iter().filter_map(|message| if let MessageToHost::SourceFilesChangedNotification(changed) = message { Some(changed) } else { None });
        Some(changes.map(|changed| changed.paths.clone()).collect())
    }

    /// Returns the paths of the projects that the client has asked to be evaluated, as far as the messages were received, oldest first.
    pub fn asked_evaluations(&self) -> Vec<String> {
        let requests =
            self.received.iter().filter_map(|message| if let MessageToHost::EvaluateProjectsRequest(request) = message { Some(request) } else { None });
        requests.flat_map(|request| request.project_paths.clone()).collect()
    }

    /// Returns every message received so far, oldest first.
    pub fn received(&self) -> &[MessageToHost] {
        &self.received
    }

    /// Receives the client's messages until it closes the connection, and returns whether it did in time.
    pub fn wait_until_closed(&mut self) -> bool {
        loop {
            match self.messages.recv_timeout(self.wait_limit) {
                Ok(message) => self.received.push(message),
                Err(RecvTimeoutError::Disconnected) => return true,
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    /// Returns the version and text of the document at `path` as the messages received so far leave the host's copy of
    /// it; `None` when the document is not open, or when a change could not be applied to the text it refers to.
    pub fn mirrored_document(&self, path: &str) -> Option<(u64, String)> {
        let mut documents: HashMap<&str, Option<(u64, String)>> = HashMap::new();
        for message in &self.received {
            match message {
                MessageToHost::DocumentOpenedNotification(opened) => {
                    documents.insert(&opened.path, Some((opened.version, opened.text.clone())));
                }
                MessageToHost::DocumentChangedNotification(changed) => {
                    if let Some(document) = documents.get_mut(changed.path.as_str()) {
                        let changed_text = document.as_ref().and_then(|(_, text)| apply_changes(text, &changed.changes));
                        *document = changed_text.map(|text| (changed.version, text));
                    }
                }
                MessageToHost::DocumentClosedNotification(closed) => {
                    documents.remove(closed.path.as_str());
                }
                MessageToHost::EvaluateProjectsRequest(_)
                | MessageToHost::ProjectPropertiesRequest(_)
                | MessageToHost::CancelRequestNotification(_)
                | MessageToHost::OpenWorkspaceRequest(_)
                | MessageToHost::WorkspaceClosedNotification(_)
                | MessageToHost::SourceFilesAddedNotification(_)
                | MessageToHost::SourceFilesChangedNotification(_)
                | MessageToHost::ClassifyRequest(_)
                | MessageToHost::CountReferencesRequest(_)
                | MessageToHost::HighlightSymbolRequest(_)
                | MessageToHost::DescribeSymbolRequest(_)
                | MessageToHost::ParameterInfoRequest(_)
                | MessageToHost::InheritanceMarginRequest(_)
                | MessageToHost::SymbolLocationRequest(_)
                | MessageToHost::FindReferencesRequest(_)
                | MessageToHost::ReferencesTakenNotification(_)
                | MessageToHost::ListDeclarationsRequest(_)
                | MessageToHost::DeclarationsTakenNotification(_)
                | MessageToHost::UnnecessaryCodeRequest(_)
                | MessageToHost::DiagnosticsRequest(_)
                | MessageToHost::QuickActionsRequest(_)
                | MessageToHost::QuickActionChangesRequest(_)
                | MessageToHost::RenamePlacesRequest(_)
                | MessageToHost::RenameRequest(_)
                | MessageToHost::ReadExpressionRequest(_)
                | MessageToHost::FormatRequest(_)
                | MessageToHost::CompletionRequest(_)
                | MessageToHost::CompletionDescriptionRequest(_)
                | MessageToHost::CompletionCommitRequest(_)
                | MessageToHost::BuildSolutionRequest(_)
                | MessageToHost::BuildOutputTakenNotification(_)
                | MessageToHost::DiscoverTestsRequest(_)
                | MessageToHost::RunTestsRequest(_)
                | MessageToHost::ListProjectKindsRequest(_)
                | MessageToHost::ListPackageSourcesRequest(_)
                | MessageToHost::SearchPackagesRequest(_)
                | MessageToHost::ListInstalledPackagesRequest(_)
                | MessageToHost::CheckPackagesRequest(_)
                | MessageToHost::ListPackageVersionsRequest(_)
                | MessageToHost::DescribePackageRequest(_)
                | MessageToHost::ReadPackageTextRequest(_)
                | MessageToHost::ReadPackageIconRequest(_)
                | MessageToHost::PreparePackageChangeRequest(_)
                | MessageToHost::CreateProjectRequest(_) => {}
            }
        }
        documents.remove(path).flatten()
    }

    /// Returns the thread the client started this host on.
    pub const fn connecting_thread(&self) -> ThreadId {
        self.connecting_thread
    }

    /// Makes the host exit: its output ends, so the client's next read finds the end of the stream.
    pub fn exit(self) {
        drop(self);
    }
}

impl fmt::Debug for FakeHostProcess {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FakeHostProcess").field("received", &self.received).field("connecting_thread", &self.connecting_thread).finish_non_exhaustive()
    }
}

/// Wakes the thread that waits for a future.
struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Starts a fake host for a client: hands its end of two pipes to the test through `started_sender`, and returns the
/// other end to the client. Fails while `failing_start_count` asks for failures. The host waits `wait_limit` for each
/// of the client's messages.
fn connect(started_sender: &Sender<FakeHostProcess>, failing_start_count: &Mutex<usize>, wait_limit: Duration) -> Result<HostConnection, WorkspaceError> {
    {
        let mut failing = failing_start_count.lock();
        if *failing > 0 {
            *failing -= 1;
            return Err(WorkspaceError::HostStartFailed { reason: "the fake host was told to fail this start".to_owned() });
        }
    }
    let start_failed = |error: io::Error| WorkspaceError::HostStartFailed { reason: error.to_string() };
    let (client_reader, host_writer) = io::pipe().map_err(start_failed)?;
    let (host_reader, client_writer) = io::pipe().map_err(start_failed)?;
    let (message_sender, messages) = mpsc::channel();
    thread::spawn(move || read_client_messages(host_reader, &message_sender));
    let process = FakeHostProcess { writer: host_writer, messages, received: Vec::new(), told_count: 0, connecting_thread: thread::current().id(), wait_limit };
    started_sender.send(process).map_err(|_| WorkspaceError::HostStartFailed { reason: "the test no longer takes started hosts".to_owned() })?;
    Ok(HostConnection { reader: Box::new(BufReader::new(client_reader)), writer: Box::new(client_writer), process: None })
}

/// Decodes the lines the client writes to `reader` and sends them to `messages`, until the client closes the pipe,
/// writes a line that is not a message to the host, or the test drops the host.
fn read_client_messages(reader: PipeReader, messages: &Sender<MessageToHost>) {
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        line.clear();
        if !matches!(reader.read_line(&mut line), Ok(byte_count) if byte_count > 0) {
            break;
        }
        let Ok(message) = serde_json::from_str::<MessageToHost>(line.trim_end_matches(['\n', '\r'])) else { break };
        if messages.send(message).is_err() {
            break;
        }
    }
}

/// Returns `text` with `changes` applied: their UTF-16 ranges refer to `text`, in order and without overlapping. `None`
/// when a range does not fit `text`.
fn apply_changes(text: &str, changes: &[DocumentChange]) -> Option<String> {
    let mut result_text = String::with_capacity(text.len());
    let mut copied_until = 0;
    for change in changes {
        let start = byte_offset_of_utf16(text, change.start.get())?;
        let end = byte_offset_of_utf16(text, change.end.get())?;
        if start < copied_until || end < start {
            return None;
        }
        result_text.push_str(text.get(copied_until..start)?);
        result_text.push_str(&change.text);
        copied_until = end;
    }
    result_text.push_str(text.get(copied_until..)?);
    Some(result_text)
}

/// Returns the byte offset in `text` of the position `units` UTF-16 code units from its start; `None` when that is
/// inside a character or past the end.
fn byte_offset_of_utf16(text: &str, units: u32) -> Option<usize> {
    let mut counted = 0_u32;
    for (index, character) in text.char_indices() {
        if counted == units {
            return Some(index);
        }
        counted = counted.checked_add(u32::try_from(character.len_utf16()).ok()?)?;
        if counted > units {
            return None;
        }
    }
    (counted == units).then_some(text.len())
}
