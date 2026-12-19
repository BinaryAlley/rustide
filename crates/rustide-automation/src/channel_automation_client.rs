//! The [`ChannelAutomationClient`] type and [`start_automation`].

use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use gpui::{App, AppContext as _, Global, Task};
use rustide_commands::AgentConnectionId;
use rustide_user_interface::{AgentConnections, ExitWork, WorkGuard, WorkInProgress, register_exit_work};

use crate::{AutomationClient, AutomationError, AutomationRequest, AutomationResponse, automation_host::answer_request_of};

/// The number of the next connection of this process.
static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);

/// How long Rustide waits for answers to get out when it exits. They are short, and whoever asked is waiting for them.
const ANSWERING_PATIENCE: Duration = Duration::from_secs(1);

/// What agents have asked for and have not been given the answer to yet, over every connection.
#[derive(Debug, Default)]
struct Exchanges(WorkInProgress);

impl Global for Exchanges {}

/// What a connection sends to the user interface thread, in the order it happens.
#[derive(Debug)]
enum ConnectionMessage {
    /// The agent asks for something.
    Request {
        /// The connection it uses.
        connection: AgentConnectionId,
        /// What it asks for.
        request: AutomationRequest,
        /// Where to send the answer.
        reply: async_channel::Sender<AutomationResponse>,
    },
    /// The agent has gone.
    Ended(AgentConnectionId),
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
}

impl Connection {
    /// Opens a connection that sends to `sender` and notes what its agent waits for in `exchanges`.
    fn open(sender: async_channel::Sender<ConnectionMessage>, exchanges: WorkInProgress) -> Arc<Self> {
        Arc::new(Self { id: AgentConnectionId::new(NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed)), sender, exchanges })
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
/// every client is dropped, whatever its connection. Rustide does not end before the answers that are under way have got out (EXITING-020).
pub fn start_automation(app: &mut App) -> (ChannelAutomationClient, Task<()>) {
    let (sender, receiver) = async_channel::unbounded::<ConnectionMessage>();
    let task = app.spawn(async move |task_app| {
        while let Ok(message) = receiver.recv().await {
            match message {
                ConnectionMessage::Request { connection, request, reply } => {
                    let response = task_app.update(|update_app| answer_request_of(connection, request, update_app));
                    if reply.send(response).await.is_err() {
                        tracing::debug!("an automation client stopped waiting for its answer");
                    }
                }
                ConnectionMessage::Ended(connection) => task_app.update(|update_app| AgentConnections::end(update_app, connection)),
            }
        }
    });
    (ChannelAutomationClient { connection: Connection::open(sender, exchanges(app)) }, task)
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
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        let (reply, answer) = async_channel::bounded(1);
        let message = ConnectionMessage::Request { connection: self.connection.id, request, reply };
        self.connection.sender.send_blocking(message).map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped answering".to_owned() })?;
        answer.recv_blocking().map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped before answering".to_owned() })
    }

    fn begin_exchange(&self) -> Option<WorkGuard> {
        Some(self.connection.exchanges.begin())
    }
}
