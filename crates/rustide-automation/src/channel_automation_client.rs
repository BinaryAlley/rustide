//! The [`ChannelAutomationClient`] type and [`start_automation`].

use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use gpui::{App, AppContext as _, AsyncApp, FutureExt as _, Global, Task};
use parking_lot::Mutex;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{
    AgentConnections, AgentFolders, AgentPermissions, CommandDispatcher, ExitWork, FolderPlace, StateRegistry, WorkGuard, WorkInProgress, register_exit_work,
};

use crate::{AutomationClient, AutomationError, AutomationRequest, AutomationResponse, automation_host::answer_request_of};

/// The number of the next connection of this process.
static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);

/// How long Rustide waits for answers to get out when it exits. They are short, and whoever asked is waiting for them.
const ANSWERING_PATIENCE: Duration = Duration::from_secs(1);

/// How long the reading of a state waits for what is done in the background before it (COMPARE-105). A disk may never answer.
const PREPARING_PATIENCE: Duration = Duration::from_secs(10);

/// What agents have asked for and have not been given the answer to yet, over every connection.
#[derive(Debug, Default)]
struct Exchanges(WorkInProgress);

impl Global for Exchanges {}

/// What a connection sends to the user interface thread, in the order it happens.
#[derive(Debug)]
enum ConnectionMessage {
    /// The agent has come.
    Began(AgentConnectionId),
    /// The agent was given folders.
    Folders {
        /// The connection it uses.
        connection: AgentConnectionId,
        /// The folders, with where they lead.
        folders: Vec<FolderPlace>,
    },
    /// The agent asks for something.
    Request {
        /// The connection it uses.
        connection: AgentConnectionId,
        /// What it asks for.
        asked: AskedRequest,
    },
    /// The agent has gone.
    Ended(AgentConnectionId),
}

/// A request with the way back to whoever sent it.
#[derive(Debug)]
struct AskedRequest {
    /// What the agent asks for.
    request: AutomationRequest,
    /// Where to send the answer.
    reply: async_channel::Sender<AutomationResponse>,
}

/// What answers one connection. Dropping it ends what the connection still waits for, without an answer.
struct ConnectionAnswering {
    /// Takes the requests of the connection, in their order.
    requests: async_channel::Sender<AskedRequest>,
    /// Answers them, one after the other.
    _answering: Task<()>,
}

impl ConnectionAnswering {
    /// Starts to answer the requests of `connection`.
    fn start(connection: AgentConnectionId, app: &AsyncApp) -> Self {
        let (requests, asked) = async_channel::unbounded::<AskedRequest>();
        let answering = app.spawn(async move |task_app| {
            while let Ok(AskedRequest { request, reply }) = asked.recv().await {
                // Without an answer the agent learns that its connection has ended, when `reply` is dropped.
                let Some(response) = answer_agent(connection, request, task_app).await else { continue };
                if reply.send(response).await.is_err() {
                    tracing::debug!("an automation client stopped waiting for its answer");
                }
            }
        });
        Self { requests, _answering: answering }
    }
}

/// A connection, which ends when the last client that uses it is dropped.
#[derive(Debug)]
struct Connection {
    /// Its number.
    id: AgentConnectionId,
    /// Where its messages go.
    sender: async_channel::Sender<ConnectionMessage>,
    /// What agents wait for.
    exchanges: WorkInProgress,
    /// The folders that were announced, or `None` while nothing has been said.
    announced_folders: Mutex<Option<Vec<PathBuf>>>,
}

impl Connection {
    /// Opens a connection that sends to `sender` and notes what its agent waits for in `exchanges`.
    fn open(sender: async_channel::Sender<ConnectionMessage>, exchanges: WorkInProgress) -> Arc<Self> {
        Arc::new(Self { id: AgentConnectionId::new(NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed)), sender, exchanges, announced_folders: Mutex::new(None) })
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if self.sender.try_send(ConnectionMessage::Ended(self.id)).is_err() {
            tracing::debug!("an automation connection ended after Rustide stopped answering");
        }
    }
}

/// An [`AutomationClient`] for a Rustide in the same process. Requests are answered on the user interface thread,
/// between frames, so they never block it (AGENTS.md rule 63). Calls block the calling thread until the answer
/// arrives, so they MUST NOT be made from the user interface thread itself.
///
/// Its clones are the same agent: they share one connection, which ends when the last of them is dropped. Then the question that the agent caused gets the way
/// out (QUESTION-065). [`ChannelAutomationClient::new_connection`] returns a client for another agent.
#[derive(Debug, Clone)]
pub struct ChannelAutomationClient {
    /// The connection.
    connection: Arc<Connection>,
}

impl ChannelAutomationClient {
    /// Returns a client for the same Rustide with a connection of its own.
    #[must_use]
    pub fn new_connection(&self) -> Self {
        Self { connection: Connection::open(self.connection.sender.clone(), self.connection.exchanges.clone()) }
    }
}

/// Starts answering automation requests in `app`. Returns a client and the task that answers; the task ends when
/// every client is dropped, whatever its connection. Each connection waits for itself: its requests are answered in their order, and no other connection waits
/// for them (MCPOPTIONS-059). Rustide does not end before the answers that are under way have got out (EXITING-020).
pub fn start_automation(app: &mut App) -> (ChannelAutomationClient, Task<()>) {
    let (sender, receiver) = async_channel::unbounded::<ConnectionMessage>();
    let task = app.spawn(async move |task_app| {
        let answered = Rc::new(RefCell::new(HashMap::<AgentConnectionId, ConnectionAnswering>::new()));
        let kept = Rc::clone(&answered);
        // This also hears of connections that end without a message of theirs, when MCP is switched off.
        let _ending = task_app.update(|update_app| {
            update_app.observe_global::<AgentConnections>(move |ending_app| {
                kept.borrow_mut().retain(|connection, _| !AgentConnections::has_ended(ending_app, CommandOrigin::Agent(Some(*connection))));
            })
        });
        while let Ok(message) = receiver.recv().await {
            match message {
                ConnectionMessage::Request { connection, asked } => {
                    let requests = answered.borrow_mut().entry(connection).or_insert_with(|| ConnectionAnswering::start(connection, task_app)).requests.clone();
                    if requests.send(asked).await.is_err() {
                        tracing::debug!("an agent asked for something after its connection had ended");
                    }
                }
                ConnectionMessage::Began(connection) => task_app.update(|update_app| AgentConnections::connect(update_app, connection)),
                ConnectionMessage::Folders { connection, folders } => task_app.update(|update_app| AgentFolders::give(update_app, connection, folders)),
                ConnectionMessage::Ended(connection) => task_app.update(|update_app| AgentConnections::end(update_app, connection)),
            }
        }
    });
    (ChannelAutomationClient { connection: Connection::open(sender, exchanges(app)) }, task)
}

/// Answers the `request` that came through `connection`. Before a command runs and before a state is read, the settings file is consulted in the background, so
/// that what the user has switched off in another Rustide is off here too (MCPOPTIONS-044). That is one look at a small file for each of them, and none while
/// MCP is off. The whole update is the agent's (MCPOPTIONS-055), also one that only reads a state: what is kept from agents is kept by whom it is read for
/// (DEBUGRUN-082). A state that needs something done in the background first gets that before each reading ([`StateRegistry::prepare`]), and is read
/// without it when that takes longer than [`PREPARING_PATIENCE`]. Returns nothing when the connection has ended, or MCP is off, whether it was when the request
/// came or has been switched off meanwhile.
async fn answer_agent(connection: AgentConnectionId, request: AutomationRequest, app: &mut AsyncApp) -> Option<AutomationResponse> {
    let agent = CommandOrigin::Agent(Some(connection));
    if matches!(request, AutomationRequest::RunCommand { .. } | AutomationRequest::ReadState { .. }) {
        app.update(AgentPermissions::follow_settings_file).await;
    }
    if let AutomationRequest::ReadState { state, .. } = &request {
        let preparing = CommandDispatcher::update_for(app, agent, |update_app| StateRegistry::prepare(update_app, state));
        if preparing.with_timeout(PREPARING_PATIENCE, app.background_executor()).await.is_err() {
            tracing::warn!(state, "a state is read for an agent without its preparation, which did not end in time");
        }
    }
    CommandDispatcher::update_for(app, agent, |update_app| {
        let has_ended = AgentConnections::has_ended(update_app, agent);
        (AgentPermissions::is_mcp_on(update_app) && !has_ended).then(|| answer_request_of(connection, request, update_app))
    })
}

/// Returns what agents wait for in `app`, which Rustide finishes before it ends.
fn exchanges(app: &mut App) -> WorkInProgress {
    if let Some(known) = app.try_global::<Exchanges>() {
        return known.0.clone();
    }
    let exchanges = WorkInProgress::default();
    app.set_global(Exchanges(exchanges.clone()));
    let answered = exchanges.clone();
    let finish = Rc::new(move |finish_app: &mut App| {
        let finished = answered.clone().finished();
        finish_app.background_spawn(async move {
            finished.await;
            Ok(())
        })
    });
    if let Err(error) = register_exit_work(app, ExitWork { name: "Automation", limit: ANSWERING_PATIENCE, finish }) {
        tracing::warn!(%error, "Rustide does not wait for answers to agents when it exits");
    }
    exchanges
}

impl AutomationClient for ChannelAutomationClient {
    /// Says which folders the agent was given. This looks at the disk on the calling thread. Several sessions can use the connection one after another, so an
    /// announcement that names only folders announced before succeeds and changes nothing.
    fn announce_folders(&self, folders: &[PathBuf]) -> Result<(), AutomationError> {
        {
            let mut announced = self.connection.announced_folders.lock();
            if let Some(known) = announced.as_ref() {
                return if folders.iter().all(|folder| known.contains(folder)) { Ok(()) } else { Err(already_said()) };
            }
            // This was the one time, whatever comes of it.
            *announced = Some(Vec::new());
        }
        let places = folders.iter().map(|folder| find_folder(folder)).collect::<Result<Vec<_>, _>>()?;
        let message = ConnectionMessage::Folders { connection: self.connection.id, folders: places };
        self.connection.sender.send_blocking(message).map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped answering".to_owned() })?;
        *self.connection.announced_folders.lock() = Some(folders.to_vec());
        Ok(())
    }

    fn begin_session(&self) {
        if self.connection.sender.send_blocking(ConnectionMessage::Began(self.connection.id)).is_err() {
            tracing::debug!("an agent connected after Rustide stopped answering");
        }
    }

    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        self.connection.announced_folders.lock().get_or_insert_default();
        let (reply, answer) = async_channel::bounded(1);
        let message = ConnectionMessage::Request { connection: self.connection.id, asked: AskedRequest { request, reply } };
        self.connection.sender.send_blocking(message).map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped answering".to_owned() })?;
        answer.recv_blocking().map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped before answering".to_owned() })
    }

    fn begin_exchange(&self) -> Option<WorkGuard> {
        Some(self.connection.exchanges.begin())
    }
}

/// Returns the error that says that folders are announced only once, before anything else.
pub(crate) fn already_said() -> AutomationError {
    AutomationError::FoldersRefused { reason: "the folders of an agent are said once, before anything else is sent".to_owned() }
}

/// Returns `folder` with where it leads now. Changing a link later does not change the folder.
///
/// # Errors
///
/// Returns why an agent cannot be given it: the path is not a full one, it cannot be followed to its end, or no folder is there.
fn find_folder(folder: &Path) -> Result<FolderPlace, AutomationError> {
    let refused = |reason: &str| AutomationError::FoldersRefused { reason: format!("an agent cannot be given the folder {}: {reason}", folder.display()) };
    if !folder.is_absolute() {
        return Err(refused("it is not a full path"));
    }
    let place = FolderPlace::new(folder).follow();
    let end = place.followed_path().ok_or_else(|| refused("nobody can say where it leads"))?;
    if fs::metadata(end).is_ok_and(|metadata| metadata.is_dir()) { Ok(place) } else { Err(refused("there is no such folder")) }
}
