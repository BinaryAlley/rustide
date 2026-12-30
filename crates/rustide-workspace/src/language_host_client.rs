//! The [`LanguageHostClient`] type.

use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, Write},
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_host_protocol::{
    BuildOutputTakenNotification, CancelRequestNotification, ConfigurationPair, DeclarationsTakenNotification, DocumentChange, DocumentChangedNotification,
    DocumentClosedNotification, DocumentOpenedNotification, EvaluateProjectsRequest, MessageFromHost, MessageToHost, OpenWorkspaceRequest,
    ProjectPropertiesRequest, ReferencesTakenNotification, RequestId, SourceFilesAddedNotification, SourceFilesChangedNotification,
    WorkspaceClosedNotification,
};
use rustide_platform::ProcessTree;
use rustide_text::TextSnapshot;

use crate::{
    EvaluationClearance, EvaluationRefusal, HostConnection, HostLaunchOptions, LanguageHostEvent, PendingAnswers, PendingEvaluation, PendingResponse,
    WorkspaceError, host_connection::end_host, pending_response::ResponseSender, read_host_message, read_host_ready, write_host_message,
};

/// The identifier of the request that gives a new host the workspace of the one before. Its answer has no listener: the client's own request for it was
/// answered by an earlier host.
const REPEATED_LOAD: RequestId = RequestId::new(0);

/// How many stops in a row, without a response in between, make the client give up starting the host.
const STOPS_BEFORE_GIVING_UP: u32 = 3;

/// The long-lived connection to the language host, shared by everything in the frontend that needs a language service.
/// Clones share one host.
///
/// The host is started when the first message must be sent, on a background thread, never on the caller's; no method
/// blocks. Messages are written in the order they are given. Requests are matched to their responses by
/// [`RequestId`], so any number can be pending at once; dropping a [`PendingResponse`] before it is ready cancels its
/// request at the host, and so does dropping [`PendingAnswers`] before the last of them.
///
/// The client mirrors the open workspace and the open documents to the host: it keeps the solution path and each open
/// document's latest text. When the host stops (it exits, its pipes break, or it breaks the protocol), every pending
/// request fails with [`WorkspaceError::HostFailed`] and a [`LanguageHostEvent::Stopped`] is sent. The next message
/// starts a new host, which first gets the workspace and every open document's latest text, so changes made before the
/// restart are not sent twice. After three stops in a row without a single response from the host in between, the
/// client gives up: messages are dropped and requests fail at once, until
/// [`LanguageHostClient::open_workspace`] is called again. When the last clone is dropped, the host is stopped.
///
/// What evaluates projects needs an [`EvaluationClearance`], which is asked once more right before the host is told. A new host gets the workspace only when
/// that may be repeated without anybody asking for it (MCPOPTIONS-065).
#[derive(Debug, Clone)]
pub struct LanguageHostClient {
    /// The queue of messages to write, which the writer thread empties; the thread ends when every clone is dropped.
    outgoing: Sender<Outgoing>,
    /// What the client knows about the host, shared with its threads.
    state: Arc<Mutex<ClientState>>,
    /// Where the client's events arrive.
    events: Receiver<LanguageHostEvent>,
}

/// What a [`LanguageHostClient`] knows about its host, shared between the client's clones and threads.
#[derive(Debug)]
struct ClientState {
    /// The next request's identifier.
    next_request_id: u64,
    /// The requests waiting for their response.
    pending: HashMap<RequestId, ResponseSender>,
    /// The documents open in the frontend, with the version of the text that the host was last given.
    documents: HashMap<PathBuf, u64>,
    /// Whether the current host is running; `false` before the first start and after a stop.
    is_running: bool,
    /// The number of the current host's connection, counting starts.
    connection: u64,
    /// The host's process, while it runs.
    process: Option<ProcessTree>,
    /// The stops since the host last answered a request.
    stops_without_response: u32,
    /// Whether the client gave up starting the host.
    is_given_up: bool,
    /// Where the client's events go.
    events: Sender<LanguageHostEvent>,
    /// The solution configuration and platform that evaluations and the workspace use, once chosen.
    pair: Option<(String, String)>,
    /// The files of the projects that the workspace goes without, because the user has unloaded them.
    unloaded_projects: Vec<String>,
}

/// A message queued for the writer thread, with what it changes in the mirror of the workspace and the documents.
#[derive(Debug)]
enum Outgoing {
    /// A message that changes nothing in the mirror.
    Plain(MessageToHost),
    /// A message that is only worth anything to a host that runs already: one that starts later reads the same from the disk, or knows nothing of what it is
    /// about.
    OnlyWhenRunning(MessageToHost),
    /// A message that has projects evaluated, as the clearance allows.
    Evaluation(EvaluationClearance, MessageToHost),
    /// A message that opens the solution at the path, as the clearance allows, or closes it.
    Workspace(Option<(PathBuf, EvaluationClearance)>, MessageToHost),
    /// A message that gives a document's text, or closes it.
    Document(PathBuf, Option<TextSnapshot>, MessageToHost),
}

impl Outgoing {
    /// Returns the message to write.
    const fn message(&self) -> &MessageToHost {
        match self {
            Self::Plain(message)
            | Self::OnlyWhenRunning(message)
            | Self::Evaluation(_, message)
            | Self::Workspace(_, message)
            | Self::Document(_, _, message) => message,
        }
    }

    /// Checks that the message may be written now. One that has something evaluated and brings no clearance never may.
    ///
    /// # Errors
    ///
    /// Returns why not.
    fn check_clearance(&self) -> Result<(), EvaluationRefusal> {
        match self {
            Self::Evaluation(clearance, _) | Self::Workspace(Some((_, clearance)), _) => clearance.still_holds(),
            Self::Plain(message) | Self::OnlyWhenRunning(message) | Self::Workspace(None, message) | Self::Document(_, _, message) => {
                if has_projects_evaluated(message) { Err(EvaluationRefusal::Waits) } else { Ok(()) }
            }
        }
    }
}

/// The workspace and the documents as the host was told of them, in the order the messages were written.
#[derive(Debug, Default)]
struct Mirror {
    /// The open solution, with what allowed to load it.
    workspace: Option<(PathBuf, EvaluationClearance)>,
    /// The open documents' latest text.
    documents: HashMap<PathBuf, TextSnapshot>,
}

impl LanguageHostClient {
    /// Creates a client that starts the language host as `options` describe.
    pub fn start(options: HostLaunchOptions) -> Self {
        Self::with_connection(move || options.spawn())
    }

    /// Creates a client that gets each new host from `connect`, which is called on the client's background thread.
    pub fn with_connection(connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static) -> Self {
        let (outgoing, queue) = async_channel::unbounded();
        let (event_sender, events) = async_channel::unbounded();
        let state = Arc::new(Mutex::new(ClientState {
            next_request_id: 1,
            pending: HashMap::new(),
            documents: HashMap::new(),
            is_running: false,
            connection: 0,
            process: None,
            stops_without_response: 0,
            is_given_up: false,
            events: event_sender,
            pair: None,
            unloaded_projects: Vec::new(),
        }));
        let writer_state = Arc::clone(&state);
        let spawned = thread::Builder::new().name("language host writer".to_owned()).spawn(move || write_messages(&queue, &writer_state, &connect));
        if let Err(error) = spawned {
            tracing::error!(%error, "cannot start the language host writer thread");
        }
        Self { outgoing, state, events }
    }

    /// Returns the receiver of the client's events. Clones of the receiver share the events: each is received once.
    pub fn events(&self) -> Receiver<LanguageHostEvent> {
        self.events.clone()
    }

    /// Ends the running host at once, by force, because of `reason`: somebody has found that it hangs, or nobody needs it any more. Every pending request fails
    /// with it, and the next message starts a new host, as after a stop of its own. Without a running host it does nothing.
    pub fn stop_host(&self, reason: &str) {
        let connection = self.state.lock().connection;
        stopped(&self.state, connection, reason);
    }

    /// Returns how many hosts were started until now, so the number differs each time a new one runs.
    pub fn start_count(&self) -> u64 {
        self.state.lock().connection
    }

    /// Makes `configuration` and `platform` the solution pair that project evaluations and the language workspace use (BUILDCONFIG-021).
    pub fn set_configuration(&self, configuration: &str, platform: &str) {
        self.state.lock().pair = Some((configuration.to_owned(), platform.to_owned()));
    }

    /// Makes `projects`, given as the paths of their files, the ones that the language workspace goes without from the next time it is opened on, also in a new
    /// host (SECTX-048).
    pub fn set_unloaded_projects(&self, projects: &[PathBuf]) {
        self.state.lock().unloaded_projects = projects.iter().map(|path| path.to_string_lossy().into_owned()).collect();
    }

    /// Asks the host to load the solution at `solution_path` for its language services, replacing any workspace opened
    /// before; every new host gets it too, unless `clearance` cannot be repeated then. The response is an [`rustide_host_protocol::OpenWorkspaceResponse`].
    pub fn open_workspace(&self, solution_path: &Path, clearance: EvaluationClearance) -> PendingResponse {
        let (pair, unloaded_project_paths) = {
            let mut state = self.state.lock();
            state.is_given_up = false;
            state.stops_without_response = 0;
            (state.pair.clone(), state.unloaded_projects.clone())
        };
        let path = solution_path.to_owned();
        let solution_path = solution_path.to_string_lossy().into_owned();
        self.send_request(PendingResponse::new, |request_id| {
            let (configuration, platform) = pair.map_or((None, None), |(configuration, platform)| (Some(configuration), Some(platform)));
            let request = OpenWorkspaceRequest { request_id, solution_path, configuration, platform, unloaded_project_paths };
            Outgoing::Workspace(Some((path, clearance)), MessageToHost::OpenWorkspaceRequest(request))
        })
    }

    /// Tells the host the solution was closed, and forgets it.
    pub fn close_workspace(&self) {
        self.send(Outgoing::Workspace(None, MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {})));
    }

    /// Tells the host that the document whose file is at `path` is open with the text `snapshot`, and keeps it to send
    /// to every new host. Opening an open document again replaces its text.
    pub fn open_document(&self, path: &Path, snapshot: &TextSnapshot) {
        self.state.lock().documents.insert(path.to_owned(), snapshot.version().get());
        self.send(Outgoing::Document(path.to_owned(), Some(snapshot.clone()), MessageToHost::DocumentOpenedNotification(opened(path, snapshot))));
    }

    /// Tells the host that the open document at `path` changed into `snapshot` by `changes`, whose UTF-16 ranges refer to
    /// the text last given for it, in order and not overlapping. Does nothing for a document that is not open.
    pub fn change_document(&self, path: &Path, snapshot: &TextSnapshot, changes: Vec<DocumentChange>) {
        match self.state.lock().documents.get_mut(path) {
            Some(version) => *version = snapshot.version().get(),
            None => return,
        }
        let notification = DocumentChangedNotification { path: path.to_string_lossy().into_owned(), version: snapshot.version().get(), changes };
        self.send(Outgoing::Document(path.to_owned(), Some(snapshot.clone()), MessageToHost::DocumentChangedNotification(notification)));
    }

    /// Returns the version of the text that the host was last given for the document at `path`, or `None` when the document is not open. A request that needs
    /// no open document names it, so that the host answers for that text (EXPREAD-010).
    pub fn document_version(&self, path: &Path) -> Option<u64> {
        self.state.lock().documents.get(path).copied()
    }

    /// Tells the host that the document at `path` was closed, and forgets it.
    pub fn close_document(&self, path: &Path) {
        if self.state.lock().documents.remove(path).is_some() {
            let notification = DocumentClosedNotification { path: path.to_string_lossy().into_owned() };
            self.send(Outgoing::Document(path.to_owned(), None, MessageToHost::DocumentClosedNotification(notification)));
        }
    }

    /// Tells the host that the source files at `paths` were made, which the project at `project` compiles, so that the language services know them before the
    /// project is evaluated again (FILEOP-192). Call it before [`Self::open_document`] for such a file, so that the document is in its project from the start.
    /// Without a running host it does nothing and starts none.
    pub fn add_source_files(&self, project: &Path, paths: &[PathBuf]) {
        let notification = SourceFilesAddedNotification {
            project_path: project.to_string_lossy().into_owned(),
            paths: paths.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
        };
        self.send(Outgoing::OnlyWhenRunning(MessageToHost::SourceFilesAddedNotification(notification)));
    }

    /// Tells the host that Rustide changed, made, replaced or deleted the files at `paths` on the disk, so that the language services go by the files as they
    /// are now (DIAG-015, DIAG-016). Call it after the last of them was written. Documents that are open for the host are left out, as it has their text from
    /// the editor, and so are paths that are not absolute and those named before. More than [`SourceFilesChangedNotification::MAXIMUM_PATH_COUNT`] go in
    /// several messages, in the same order. It never waits for the host. Without a running host it does nothing and starts none.
    pub fn tell_of_changed_files(&self, paths: &[PathBuf]) {
        let mut named = HashSet::new();
        let told: Vec<&PathBuf> = {
            let state = self.state.lock();
            paths.iter().filter(|path| path.is_absolute() && !state.documents.contains_key(*path) && named.insert(*path)).collect()
        };
        for part in told.chunks(SourceFilesChangedNotification::MAXIMUM_PATH_COUNT) {
            let notification = SourceFilesChangedNotification { paths: part.iter().map(|path| path.to_string_lossy().into_owned()).collect() };
            self.send(Outgoing::OnlyWhenRunning(MessageToHost::SourceFilesChangedNotification(notification)));
        }
    }

    /// Asks the host to evaluate the project at `project` as it is on the disk now, in the pair that the solution file at `solution_path` gives it
    /// (BUILDCONFIG-024) and with the .NET SDK that the folder of that file chooses, as `clearance` allows. For a folder that is open without a solution,
    /// `solution_path` is the path of the project itself.
    pub fn evaluate_project(&self, solution_path: &Path, project: &Path, clearance: EvaluationClearance) -> PendingEvaluation {
        let solution_path = solution_path.to_string_lossy().into_owned();
        let project_paths = vec![project.to_string_lossy().into_owned()];
        let pair = self.state.lock().pair.clone();
        let request = |request_id| {
            let (configuration, platform) = pair.map_or((None, None), |(configuration, platform)| (Some(configuration), Some(platform)));
            let request = EvaluateProjectsRequest { request_id, solution_path, project_paths, configuration, platform };
            Outgoing::Evaluation(clearance, MessageToHost::EvaluateProjectsRequest(request))
        };
        PendingEvaluation::new(self.send_request(PendingResponse::new, request))
    }

    /// Asks the host what the properties `names` of the project at `project` come to in each of `pairs`, which are its own configurations, as `clearance`
    /// allows (PROJPROP-021). The file on the disk counts. The answer is a [`rustide_host_protocol::ProjectPropertiesResponse`].
    pub fn project_properties(
        &self,
        solution_path: &Path,
        project: &Path,
        (pairs, names): (Vec<ConfigurationPair>, Vec<String>),
        clearance: EvaluationClearance,
    ) -> PendingResponse {
        let solution_path = solution_path.to_string_lossy().into_owned();
        let project_path = project.to_string_lossy().into_owned();
        let request = |request_id| {
            let request = ProjectPropertiesRequest { request_id, solution_path, project_path, pairs, names };
            Outgoing::Evaluation(clearance, MessageToHost::ProjectPropertiesRequest(request))
        };
        self.send_request(PendingResponse::new, request)
    }

    /// Sends the request `make` builds with a new identifier, and returns its pending response. A request to evaluate projects is answered by the first project
    /// that the host reports, or by the response when it reports none. A request that has projects evaluated fails here: it needs a clearance, so
    /// [`Self::open_workspace`] and [`Self::evaluate_project`] are the ways for it.
    pub fn request(&self, make: impl FnOnce(RequestId) -> MessageToHost) -> PendingResponse {
        self.send_request(PendingResponse::new, |request_id| Outgoing::Plain(make(request_id)))
    }

    /// Sends the request `make` builds with a new identifier, which the host answers with several messages, and returns its pending answers.
    pub fn request_answers(&self, make: impl FnOnce(RequestId) -> MessageToHost) -> PendingAnswers {
        self.send_request(PendingAnswers::new, |request_id| Outgoing::Plain(make(request_id)))
    }

    /// Tells the host that one more batch of the references that the request `request_id` has found was taken, so that it goes on (FINDREF-026). Without a
    /// running host it does nothing and starts none.
    pub fn take_references(&self, request_id: RequestId) {
        let notification = ReferencesTakenNotification { request_id, batch_count: NonZeroU32::MIN };
        self.send(Outgoing::OnlyWhenRunning(MessageToHost::ReferencesTakenNotification(notification)));
    }

    /// Tells the host that one more batch of the declarations that the request `request_id` asks for was taken, so that it goes on (GOTOALL-022). Without a
    /// running host nothing is sent.
    pub fn take_declarations(&self, request_id: RequestId) {
        let notification = DeclarationsTakenNotification { request_id, batch_count: NonZeroU32::MIN };
        self.send(Outgoing::OnlyWhenRunning(MessageToHost::DeclarationsTakenNotification(notification)));
    }

    /// Tells the host that one more batch of the output of the request `request_id` was taken, so that it goes on (NUGET-031). Without a running host it does
    /// nothing and starts none.
    pub fn take_output(&self, request_id: RequestId) {
        let notification = BuildOutputTakenNotification { request_id, batch_count: NonZeroU32::MIN };
        self.send(Outgoing::OnlyWhenRunning(MessageToHost::BuildOutputTakenNotification(notification)));
    }

    /// Sends the request `make` builds with a new identifier, and returns what `wait` makes to wait for the answer with, from the identifier and what cancels
    /// the request.
    fn send_request<Pending>(
        &self,
        wait: impl FnOnce(RequestId, Box<dyn FnOnce() + Send>) -> (Pending, ResponseSender),
        make: impl FnOnce(RequestId) -> Outgoing,
    ) -> Pending {
        let (request_id, is_given_up) = {
            let mut state = self.state.lock();
            let request_id = RequestId::new(state.next_request_id);
            state.next_request_id = state.next_request_id.saturating_add(1);
            (request_id, state.is_given_up)
        };
        let outgoing = self.outgoing.downgrade();
        let state = Arc::downgrade(&self.state);
        let cancel = Box::new(move || {
            let was_pending = state.upgrade().is_some_and(|state| state.lock().pending.remove(&request_id).is_some());
            if was_pending && let Some(outgoing) = outgoing.upgrade() {
                let cancellation = Outgoing::OnlyWhenRunning(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id }));
                if outgoing.try_send(cancellation).is_err() {
                    tracing::debug!("a cancellation was dropped because the client is stopping");
                }
            }
        });
        let (pending, sender) = wait(request_id, cancel);
        if is_given_up {
            sender.fail(given_up());
            return pending;
        }
        self.state.lock().pending.insert(request_id, sender);
        self.send(make(request_id));
        pending
    }

    /// Queues `message` for the writer thread.
    fn send(&self, message: Outgoing) {
        if self.outgoing.try_send(message).is_err() {
            tracing::debug!("a message to the language host was dropped because the client is stopping");
        }
    }
}

/// The writer thread: writes each queued message to the host, starting a host first when none runs, until every clone
/// of the client is dropped; then stops the host. It keeps the mirror in the order of the messages, so a new host gets
/// the workspace and documents as they are at the message that starts it.
fn write_messages(queue: &Receiver<Outgoing>, state: &Arc<Mutex<ClientState>>, connect: &dyn Fn() -> Result<HostConnection, WorkspaceError>) {
    let mut writer: Option<(u64, Box<dyn Write + Send>)> = None;
    let mut mirror = Mirror::default();
    while let Ok(outgoing) = queue.recv_blocking() {
        note_in_mirror(&mut mirror, &outgoing);
        let message = outgoing.message();
        if state.lock().is_given_up {
            fail_request(state, message, given_up);
            continue;
        }
        let running = {
            let current = state.lock();
            current.is_running.then_some(current.connection)
        };
        if running.is_none() && matches!(outgoing, Outgoing::OnlyWhenRunning(_)) {
            continue;
        }
        if running.is_none() || writer.as_ref().map(|(connection, _)| *connection) != running {
            writer = None;
            match start_host(state, connect) {
                Ok((connection, mut started)) => match replay(&mirror, &mut started, &outgoing, state) {
                    Ok(()) => writer = Some((connection, started)),
                    Err(error) => {
                        stopped(state, connection, &error.to_string());
                        fail_request(state, message, || error.clone());
                        continue;
                    }
                },
                Err(error) => {
                    fail_request(state, message, || error.clone());
                    continue;
                }
            }
            // The replay gave the new host the document as this message leaves it.
            if matches!(outgoing, Outgoing::Document(..)) {
                continue;
            }
        }
        let Some((connection, stream)) = writer.as_mut() else { continue };
        if let Err(refusal) = outgoing.check_clearance() {
            if matches!(outgoing, Outgoing::Workspace(..)) {
                tell_listeners(state, LanguageHostEvent::WorkspaceWaits);
            }
            fail_request(state, message, || refusal.into());
            continue;
        }
        if let Err(error) = write_host_message(stream, message) {
            let connection = *connection;
            writer = None;
            stopped(state, connection, &error.to_string());
            fail_request(state, message, || error.into());
        }
    }
    let process = state.lock().process.take();
    end_host(process.as_ref());
}

/// Changes `mirror` to what a host has after `outgoing`.
fn note_in_mirror(mirror: &mut Mirror, outgoing: &Outgoing) {
    match outgoing {
        Outgoing::Plain(_) | Outgoing::OnlyWhenRunning(_) | Outgoing::Evaluation(..) => {}
        Outgoing::Workspace(workspace, _) => mirror.workspace.clone_from(workspace),
        Outgoing::Document(path, Some(snapshot), _) => {
            mirror.documents.insert(path.clone(), snapshot.clone());
        }
        Outgoing::Document(path, None, _) => {
            mirror.documents.remove(path);
        }
    }
}

/// Starts a host with `connect` and its reader thread; returns the connection's number and where to write.
fn start_host(
    state: &Arc<Mutex<ClientState>>,
    connect: &dyn Fn() -> Result<HostConnection, WorkspaceError>,
) -> Result<(u64, Box<dyn Write + Send>), WorkspaceError> {
    let connection = match connect() {
        Ok(connection) => connection,
        Err(error) => {
            record_stop(&mut state.lock(), &error.to_string());
            return Err(error);
        }
    };
    let number = {
        let mut current = state.lock();
        current.connection = current.connection.saturating_add(1);
        current.is_running = true;
        current.process = connection.process;
        current.connection
    };
    let reader_state = Arc::clone(state);
    let reader = connection.reader;
    let spawned = thread::Builder::new().name("language host reader".to_owned()).spawn(move || read_messages(reader, &reader_state, number));
    if let Err(error) = spawned {
        let reason = format!("cannot start the language host reader thread: {error}");
        stopped(state, number, &reason);
        return Err(WorkspaceError::HostFailed { reason });
    }
    Ok((number, connection.writer))
}

/// Sends the workspace and every open document of `mirror` to a new host on `writer`; the workspace is left to
/// `trigger` when that is what opens it, and left out while it may not be loaded without anybody asking for it.
fn replay(mirror: &Mirror, writer: &mut Box<dyn Write + Send>, trigger: &Outgoing, state: &Mutex<ClientState>) -> Result<(), WorkspaceError> {
    let mut messages = Vec::new();
    let repeated = mirror.workspace.as_ref().filter(|_| !matches!(trigger, Outgoing::Workspace(Some(_), _)));
    if repeated.is_some_and(|(_, clearance)| clearance.for_repeating().is_err()) {
        tell_listeners(state, LanguageHostEvent::WorkspaceWaits);
    } else if let Some((workspace, _)) = repeated {
        tell_listeners(state, LanguageHostEvent::WorkspaceRepeating);
        let (pair, unloaded_project_paths) = {
            let known = state.lock();
            (known.pair.clone(), known.unloaded_projects.clone())
        };
        let (configuration, platform) = pair.unzip();
        messages.push(MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
            request_id: REPEATED_LOAD,
            solution_path: workspace.to_string_lossy().into_owned(),
            configuration,
            platform,
            unloaded_project_paths,
        }));
    }
    messages.extend(mirror.documents.iter().map(|(path, snapshot)| MessageToHost::DocumentOpenedNotification(opened(path, snapshot))));
    for message in &messages {
        write_host_message(writer, message)?;
    }
    Ok(())
}

/// The reader thread of the connection `connection`: checks the host's ready notification, then hands each response to
/// its request, until the host stops.
fn read_messages(mut reader: Box<dyn BufRead + Send>, state: &Mutex<ClientState>, connection: u64) {
    if let Err(error) = read_host_ready(&mut *reader) {
        stopped(state, connection, &error.to_string());
        return;
    }
    let events = state.lock().events.clone();
    if events.try_send(LanguageHostEvent::Started).is_err() {
        tracing::debug!("nobody listens to the language host's events");
    }
    loop {
        let message = match read_host_message(&mut *reader) {
            Ok(message) => message,
            Err(error) => {
                stopped(state, connection, &error.to_string());
                return;
            }
        };
        if let MessageFromHost::LanguageKnowledgeChangedNotification(_) = &message
            && events.try_send(LanguageHostEvent::KnowledgeChanged).is_err()
        {
            tracing::debug!("nobody listens to the language host's events");
        }
        if let Some(request_id) = request_told_before_response(&message) {
            tell_before_response(state, request_id, message);
            continue;
        }
        let Some(request_id) = answered_request(&message) else { continue };
        if request_id == REPEATED_LOAD {
            tell_listeners(state, LanguageHostEvent::WorkspaceRepeated);
        }
        let sender = {
            let mut current = state.lock();
            current.stops_without_response = 0;
            current.pending.remove(&request_id)
        };
        if let Some(sender) = sender {
            sender.succeed(message);
        }
    }
}

/// Returns the request that `message` is a part of the answer to, when it comes before the response: references that were found, or output.
const fn request_told_before_response(message: &MessageFromHost) -> Option<RequestId> {
    if let MessageFromHost::ReferencesFoundNotification(notification) = message {
        Some(notification.request_id)
    } else if let MessageFromHost::DeclarationsFoundNotification(notification) = message {
        Some(notification.request_id)
    } else if let MessageFromHost::BuildOutputNotification(notification) = message {
        Some(notification.request_id)
    } else {
        None
    }
}

/// Returns the request that `message` is the answer to, or `None` when it is no answer or more of them come.
const fn answered_request(message: &MessageFromHost) -> Option<RequestId> {
    match message {
        MessageFromHost::EvaluateProjectsResponse(response) => Some(response.request_id),
        MessageFromHost::ProjectPropertiesResponse(response) => Some(response.request_id),
        MessageFromHost::OpenWorkspaceResponse(response) => Some(response.request_id),
        MessageFromHost::ClassifyResponse(response) => Some(response.request_id),
        MessageFromHost::CompletionResponse(response) => Some(response.request_id),
        MessageFromHost::CompletionDescriptionResponse(response) => Some(response.request_id),
        MessageFromHost::CompletionCommitResponse(response) => Some(response.request_id),
        MessageFromHost::CountReferencesResponse(response) => Some(response.request_id),
        MessageFromHost::FindCallersResponse(response) => Some(response.request_id),
        MessageFromHost::HighlightSymbolResponse(response) => Some(response.request_id),
        MessageFromHost::DescribeSymbolResponse(response) => Some(response.request_id),
        MessageFromHost::ParameterInfoResponse(response) => Some(response.request_id),
        MessageFromHost::InheritanceMarginResponse(response) => Some(response.request_id),
        MessageFromHost::SymbolLocationResponse(response) => Some(response.request_id),
        MessageFromHost::FindReferencesResponse(response) => Some(response.request_id),
        MessageFromHost::ListDeclarationsResponse(response) => Some(response.request_id),
        MessageFromHost::UnnecessaryCodeResponse(response) => Some(response.request_id),
        MessageFromHost::DiagnosticsResponse(response) => Some(response.request_id),
        MessageFromHost::QuickActionsResponse(response) => Some(response.request_id),
        MessageFromHost::QuickActionChangesResponse(response) => Some(response.request_id),
        MessageFromHost::RenamePlacesResponse(response) => Some(response.request_id),
        MessageFromHost::RenameResponse(response) => Some(response.request_id),
        MessageFromHost::ReadExpressionResponse(response) => Some(response.request_id),
        MessageFromHost::FormatResponse(response) => Some(response.request_id),
        MessageFromHost::OrganizeUsingsResponse(response) => Some(response.request_id),
        MessageFromHost::BuildSolutionResponse(response) => Some(response.request_id),
        MessageFromHost::DiscoverTestsResponse(response) => Some(response.request_id),
        MessageFromHost::RunTestsResponse(response) => Some(response.request_id),
        MessageFromHost::ListProjectKindsResponse(response) => Some(response.request_id),
        MessageFromHost::CreateProjectResponse(response) => Some(response.request_id),
        MessageFromHost::ListPackageSourcesResponse(response) => Some(response.request_id),
        MessageFromHost::ListPackageFilesResponse(response) => Some(response.request_id),
        MessageFromHost::SearchPackagesResponse(response) => Some(response.request_id),
        MessageFromHost::ListInstalledPackagesResponse(response) => Some(response.request_id),
        MessageFromHost::CheckPackagesResponse(response) => Some(response.request_id),
        MessageFromHost::ListPackageVersionsResponse(response) => Some(response.request_id),
        MessageFromHost::DescribePackageResponse(response) => Some(response.request_id),
        MessageFromHost::ReadPackageTextResponse(response) => Some(response.request_id),
        MessageFromHost::ReadPackageIconResponse(response) => Some(response.request_id),
        MessageFromHost::PreparePackageChangeResponse(response) => Some(response.request_id),
        MessageFromHost::ReadDumpResponse(response) => Some(response.request_id),
        MessageFromHost::ProjectEvaluatedNotification(notification) => Some(notification.request_id),
        MessageFromHost::LanguageKnowledgeChangedNotification(_)
        | MessageFromHost::HostReadyNotification(_)
        | MessageFromHost::BuildStartedNotification(_)
        | MessageFromHost::ProjectBuildStartedNotification(_)
        | MessageFromHost::BuildOutputNotification(_)
        | MessageFromHost::ProjectBuildFinishedNotification(_)
        | MessageFromHost::TestsDiscoveredNotification(_)
        | MessageFromHost::TestRunStartedNotification(_)
        | MessageFromHost::TestResultsNotification(_)
        | MessageFromHost::TestOutputNotification(_)
        | MessageFromHost::TestsCollectedNotification(_)
        | MessageFromHost::ProjectCreationPlannedNotification(_)
        | MessageFromHost::DumpReadProgressNotification(_)
        | MessageFromHost::ReferencesFoundNotification(_)
        | MessageFromHost::DeclarationsFoundNotification(_) => None,
    }
}

/// Hands `message`, which comes before the response to the request `request_id`, to whoever waits for the answers. Nobody may any more (FINDREF-028).
fn tell_before_response(state: &Mutex<ClientState>, request_id: RequestId, message: MessageFromHost) {
    let sender = {
        let mut current = state.lock();
        current.stops_without_response = 0;
        current.pending.get(&request_id).and_then(ResponseSender::before_response)
    };
    if sender.is_none_or(|sender| sender.try_send(Ok(message)).is_err()) {
        tracing::debug!(%request_id, "a message arrived for a request that nobody waits for");
    }
}

/// Takes the stop of the connection `connection` into account, unless it was already.
fn stopped(state: &Mutex<ClientState>, connection: u64, reason: &str) {
    let mut current = state.lock();
    if current.connection != connection || !current.is_running {
        return;
    }
    record_stop(&mut current, reason);
}

/// Marks the host stopped for `reason`: ends its process, fails every pending request and tells the listeners.
fn record_stop(state: &mut ClientState, reason: &str) {
    state.is_running = false;
    end_host(state.process.take().as_ref());
    state.stops_without_response = state.stops_without_response.saturating_add(1);
    state.is_given_up = state.stops_without_response >= STOPS_BEFORE_GIVING_UP;
    tracing::warn!(reason, is_given_up = state.is_given_up, "the language host stopped");
    // The event goes first, so that whoever sees a request fail can already see why.
    if state.events.try_send(LanguageHostEvent::Stopped { reason: reason.to_owned(), is_given_up: state.is_given_up }).is_err() {
        tracing::debug!("nobody listens to the language host's events");
    }
    for (_, sender) in state.pending.drain() {
        sender.fail(WorkspaceError::HostFailed { reason: reason.to_owned() });
    }
}

/// Tells the listeners what `event` says.
fn tell_listeners(state: &Mutex<ClientState>, event: LanguageHostEvent) {
    if state.lock().events.try_send(event).is_err() {
        tracing::debug!("nobody listens to the language host's events");
    }
}

/// Returns whether `message` has a host evaluate projects, which runs what their files say.
const fn has_projects_evaluated(message: &MessageToHost) -> bool {
    match message {
        MessageToHost::EvaluateProjectsRequest(_)
        | MessageToHost::ProjectPropertiesRequest(_)
        | MessageToHost::OpenWorkspaceRequest(_)
        | MessageToHost::BuildSolutionRequest(_)
        | MessageToHost::DiscoverTestsRequest(_)
        | MessageToHost::RunTestsRequest(_) => true,
        MessageToHost::ClassifyRequest(_)
        | MessageToHost::CompletionRequest(_)
        | MessageToHost::CompletionDescriptionRequest(_)
        | MessageToHost::CompletionCommitRequest(_)
        | MessageToHost::CountReferencesRequest(_)
        | MessageToHost::FindCallersRequest(_)
        | MessageToHost::FindReferencesRequest(_)
        | MessageToHost::ReferencesTakenNotification(_)
        | MessageToHost::ListDeclarationsRequest(_)
        | MessageToHost::DeclarationsTakenNotification(_)
        | MessageToHost::HighlightSymbolRequest(_)
        | MessageToHost::DescribeSymbolRequest(_)
        | MessageToHost::ParameterInfoRequest(_)
        | MessageToHost::InheritanceMarginRequest(_)
        | MessageToHost::SymbolLocationRequest(_)
        | MessageToHost::UnnecessaryCodeRequest(_)
        | MessageToHost::DiagnosticsRequest(_)
        | MessageToHost::QuickActionsRequest(_)
        | MessageToHost::QuickActionChangesRequest(_)
        | MessageToHost::RenamePlacesRequest(_)
        | MessageToHost::RenameRequest(_)
        | MessageToHost::ReadExpressionRequest(_)
        | MessageToHost::FormatRequest(_)
        | MessageToHost::OrganizeUsingsRequest(_)
        | MessageToHost::ListProjectKindsRequest(_)
        | MessageToHost::CreateProjectRequest(_)
        | MessageToHost::ListPackageSourcesRequest(_)
        | MessageToHost::ListPackageFilesRequest(_)
        | MessageToHost::SearchPackagesRequest(_)
        | MessageToHost::ListInstalledPackagesRequest(_)
        | MessageToHost::CheckPackagesRequest(_)
        | MessageToHost::ListPackageVersionsRequest(_)
        | MessageToHost::DescribePackageRequest(_)
        | MessageToHost::ReadPackageTextRequest(_)
        | MessageToHost::ReadPackageIconRequest(_)
        | MessageToHost::PreparePackageChangeRequest(_)
        | MessageToHost::ReadDumpRequest(_)
        | MessageToHost::CancelRequestNotification(_)
        | MessageToHost::UseTestCollectorsNotification(_)
        | MessageToHost::DocumentOpenedNotification(_)
        | MessageToHost::DocumentChangedNotification(_)
        | MessageToHost::DocumentClosedNotification(_)
        | MessageToHost::WorkspaceClosedNotification(_)
        | MessageToHost::SourceFilesAddedNotification(_)
        | MessageToHost::SourceFilesChangedNotification(_)
        | MessageToHost::BuildOutputTakenNotification(_) => false,
    }
}

/// Fails `message`'s pending response with `error`, if it is a request.
fn fail_request(state: &Mutex<ClientState>, message: &MessageToHost, error: impl FnOnce() -> WorkspaceError) {
    let request_id = match message {
        MessageToHost::EvaluateProjectsRequest(request) => request.request_id,
        MessageToHost::ProjectPropertiesRequest(request) => request.request_id,
        MessageToHost::OpenWorkspaceRequest(request) => request.request_id,
        MessageToHost::ClassifyRequest(request) => request.request_id,
        MessageToHost::CompletionRequest(request) => request.request_id,
        MessageToHost::CompletionDescriptionRequest(request) => request.request_id,
        MessageToHost::CompletionCommitRequest(request) => request.request_id,
        MessageToHost::CountReferencesRequest(request) => request.request_id,
        MessageToHost::FindCallersRequest(request) => request.request_id,
        MessageToHost::HighlightSymbolRequest(request) => request.request_id,
        MessageToHost::DescribeSymbolRequest(request) => request.request_id,
        MessageToHost::ParameterInfoRequest(request) => request.request_id,
        MessageToHost::InheritanceMarginRequest(request) => request.request_id,
        MessageToHost::SymbolLocationRequest(request) => request.request_id,
        MessageToHost::FindReferencesRequest(request) => request.request_id,
        MessageToHost::ListDeclarationsRequest(request) => request.request_id,
        MessageToHost::UnnecessaryCodeRequest(request) => request.request_id,
        MessageToHost::DiagnosticsRequest(request) => request.request_id,
        MessageToHost::QuickActionsRequest(request) => request.request_id,
        MessageToHost::QuickActionChangesRequest(request) => request.request_id,
        MessageToHost::RenamePlacesRequest(request) => request.request_id,
        MessageToHost::RenameRequest(request) => request.request_id,
        MessageToHost::ReadExpressionRequest(request) => request.request_id,
        MessageToHost::FormatRequest(request) => request.request_id,
        MessageToHost::OrganizeUsingsRequest(request) => request.request_id,
        MessageToHost::BuildSolutionRequest(request) => request.request_id,
        MessageToHost::DiscoverTestsRequest(request) => request.request_id,
        MessageToHost::RunTestsRequest(request) => request.request_id,
        MessageToHost::ListProjectKindsRequest(request) => request.request_id,
        MessageToHost::CreateProjectRequest(request) => request.request_id,
        MessageToHost::ListPackageSourcesRequest(request) => request.request_id,
        MessageToHost::ListPackageFilesRequest(request) => request.request_id,
        MessageToHost::SearchPackagesRequest(request) => request.request_id,
        MessageToHost::ListInstalledPackagesRequest(request) => request.request_id,
        MessageToHost::CheckPackagesRequest(request) => request.request_id,
        MessageToHost::ListPackageVersionsRequest(request) => request.request_id,
        MessageToHost::DescribePackageRequest(request) => request.request_id,
        MessageToHost::ReadPackageTextRequest(request) => request.request_id,
        MessageToHost::ReadPackageIconRequest(request) => request.request_id,
        MessageToHost::PreparePackageChangeRequest(request) => request.request_id,
        MessageToHost::ReadDumpRequest(request) => request.request_id,
        MessageToHost::CancelRequestNotification(_)
        | MessageToHost::UseTestCollectorsNotification(_)
        | MessageToHost::DocumentOpenedNotification(_)
        | MessageToHost::DocumentChangedNotification(_)
        | MessageToHost::DocumentClosedNotification(_)
        | MessageToHost::WorkspaceClosedNotification(_)
        | MessageToHost::SourceFilesAddedNotification(_)
        | MessageToHost::SourceFilesChangedNotification(_)
        | MessageToHost::ReferencesTakenNotification(_)
        | MessageToHost::DeclarationsTakenNotification(_)
        | MessageToHost::BuildOutputTakenNotification(_) => return,
    };
    let sender = state.lock().pending.remove(&request_id);
    if let Some(sender) = sender {
        sender.fail(error());
    }
}

/// Returns the error of a request made after the client gave up.
fn given_up() -> WorkspaceError {
    WorkspaceError::HostFailed { reason: "the language host stopped too often and is no longer started".to_owned() }
}

/// Returns the notification that opens the document at `path` with the text `snapshot`.
fn opened(path: &Path, snapshot: &TextSnapshot) -> DocumentOpenedNotification {
    DocumentOpenedNotification { path: path.to_string_lossy().into_owned(), version: snapshot.version().get(), text: snapshot.to_text() }
}

#[cfg(test)]
#[path = "../tests/unit/language_host_client.rs"]
mod tests;
