//! The [`AutomationListener`] type and [`listen_for_automation`]: serving automation requests to other processes over the loopback interface.

use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use parking_lot::Mutex;

use crate::{
    AutomationClient, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse, ChannelAutomationClient,
    channel_automation_client::already_said,
    connect_message::{ConnectRequest, ConnectResponse},
};

/// The longest line accepted from a client, in bytes. Longer lines end the connection.
pub(crate) const MAXIMUM_LINE_LENGTH: usize = 16 * 1024 * 1024;

/// How long closing waits for the thread that accepts connections to notice. It is on the same computer.
const CLOSING_PATIENCE: Duration = Duration::from_secs(1);

/// What the threads of a listener share.
#[derive(Debug, Default)]
struct ListenerState {
    /// Whether nobody is answered any more.
    is_closed: AtomicBool,
    /// The connections that are served, by a number of their own.
    streams: Mutex<HashMap<u64, TcpStream>>,
}

/// An open loopback port through which agents reach this Rustide. It stays open until [`AutomationListener::close`], also when the listener is dropped.
#[derive(Debug)]
pub struct AutomationListener {
    /// Where it listens, and the secret that a client needs.
    endpoint: AutomationEndpoint,
    /// What its threads share.
    state: Arc<ListenerState>,
    /// The thread that accepts connections.
    accepting: JoinHandle<()>,
}

impl AutomationListener {
    /// Opens a free loopback port and serves each connection on its own thread, passing requests to `client`, each connection as an agent of its own. A
    /// connection must send the endpoint's token as its first line. The next one can say which folders the agent was given,
    /// `{"type":"connect","body":{"folders":["/work/shared"]}}`, and is answered by `{"type":"connected"}` or an [`AutomationResponse::Error`]
    /// (MCPOPTIONS-059). Every other line is one [`AutomationRequest`] in JSON, answered by one line holding an [`AutomationResponse`].
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when no port can be opened.
    pub fn start(client: ChannelAutomationClient) -> Result<Self, AutomationError> {
        let failed = |error: io::Error| AutomationError::ConnectionFailed { reason: error.to_string() };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
        let endpoint = AutomationEndpoint::new(listener.local_addr().map_err(failed)?.port());
        let state = Arc::new(ListenerState::default());
        let (token, accepting_state) = (endpoint.token.clone(), Arc::clone(&state));
        let accepting = thread::Builder::new()
            .name("automation-listener".to_owned())
            .spawn(move || accept_connections(&listener, &token, &client, &accepting_state))
            .map_err(failed)?;
        Ok(Self { endpoint, state, accepting })
    }

    /// Returns where it listens, to publish it.
    pub const fn endpoint(&self) -> &AutomationEndpoint {
        &self.endpoint
    }

    /// Closes the port and every connection. Nothing that arrives from now on is passed on; what was passed on before goes on without an answer. This waits for
    /// another thread, so it must not be called from the user interface thread.
    pub fn close(self) {
        self.state.is_closed.store(true, Ordering::SeqCst);
        // The thread sees that it is over only when a connection comes, so here is one.
        match TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.endpoint.port)), CLOSING_PATIENCE) {
            Ok(_) if self.accepting.join().is_err() => tracing::warn!("the thread that accepts agents ended unexpectedly"),
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "the port for agents closes only when the next one connects"),
        }
        for stream in self.state.streams.lock().values() {
            if let Err(error) = stream.shutdown(Shutdown::Both) {
                tracing::debug!(%error, "an automation connection had ended already");
            }
        }
    }
}

/// Opens a port as [`AutomationListener::start`] does, which stays open as long as the process runs. Returns the endpoint to publish.
///
/// # Errors
///
/// Returns the error of [`AutomationListener::start`].
pub fn listen_for_automation(client: ChannelAutomationClient) -> Result<AutomationEndpoint, AutomationError> {
    AutomationListener::start(client).map(|listener| listener.endpoint)
}

/// Serves every connection that `listener` accepts until `state` is closed.
fn accept_connections(listener: &TcpListener, token: &str, client: &ChannelAutomationClient, state: &Arc<ListenerState>) {
    for (number, stream) in (0_u64..).zip(listener.incoming().flatten()) {
        if state.is_closed.load(Ordering::SeqCst) {
            return;
        }
        match stream.try_clone() {
            Ok(shared) => state.streams.lock().insert(number, shared),
            Err(error) => {
                tracing::warn!(%error, "an automation connection could not be served");
                continue;
            }
        };
        let connection_client = client.new_connection();
        let (connection_token, connection_state) = (token.to_owned(), Arc::clone(state));
        let spawned = thread::Builder::new().name("automation-connection".to_owned()).spawn(move || {
            if let Err(error) = serve_connection(stream, &connection_token, &connection_client, &connection_state.is_closed) {
                tracing::debug!(%error, "an automation connection ended");
            }
            connection_state.streams.lock().remove(&number);
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "an automation connection could not be served");
            state.streams.lock().remove(&number);
        }
    }
}

/// Serves one connection until it closes, sends a line that is too long, or presents a wrong token, or until `is_closed`.
fn serve_connection(stream: TcpStream, token: &str, client: &dyn AutomationClient, is_closed: &AtomicBool) -> Result<(), AutomationError> {
    let disconnected = |error: io::Error| AutomationError::Disconnected { reason: error.to_string() };
    let mut writer = stream.try_clone().map_err(disconnected)?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if !read_bounded_line(&mut reader, &mut line)? || line.trim_end() != token {
        return Err(AutomationError::ConnectionFailed { reason: "the client did not present the token".to_owned() });
    }
    client.begin_session();
    let mut is_first = true;
    loop {
        line.clear();
        if is_closed.load(Ordering::SeqCst) || !read_bounded_line(&mut reader, &mut line)? || is_closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        let _exchange = client.begin_exchange();
        writer.write_all(answer_line(&line, is_first, client)?.as_bytes()).map_err(disconnected)?;
        is_first = false;
    }
}

/// Returns the answer to `line`, as a line. Only when it `is_first` can it say which folders the agent was given.
fn answer_line(line: &str, is_first: bool, client: &dyn AutomationClient) -> Result<String, AutomationError> {
    let failed = |error: AutomationError| AutomationResponse::Error { message: error.to_string() };
    let response = match serde_json::from_str::<AutomationRequest>(line) {
        Ok(request) => client.send(request).unwrap_or_else(failed),
        // A line is read a second time only when it is no request.
        Err(invalid) => match serde_json::from_str::<ConnectRequest>(line) {
            Ok(ConnectRequest::Connect { folders }) if is_first => match client.announce_folders(&folders) {
                Ok(()) => return json_line(&ConnectResponse::Connected),
                Err(refused) => failed(refused),
            },
            Ok(ConnectRequest::Connect { .. }) => failed(already_said()),
            Err(_) => AutomationResponse::Error { message: format!("the request is not valid: {invalid}") },
        },
    };
    json_line(&response)
}

/// Returns `value` as one line of JSON, ending in a newline.
pub(crate) fn json_line(value: &impl serde::Serialize) -> Result<String, AutomationError> {
    let mut text = serde_json::to_string(value).map_err(|error| AutomationError::InvalidMessage { reason: error.to_string() })?;
    text.push('\n');
    Ok(text)
}

/// Reads one line into `line`, refusing lines longer than [`MAXIMUM_LINE_LENGTH`]. Returns `false` at the end of the
/// stream.
pub(crate) fn read_bounded_line(reader: &mut impl BufRead, line: &mut String) -> Result<bool, AutomationError> {
    let read = reader
        .take(u64::try_from(MAXIMUM_LINE_LENGTH).unwrap_or(u64::MAX))
        .read_line(line)
        .map_err(|error| AutomationError::Disconnected { reason: error.to_string() })?;
    if read == 0 {
        return Ok(false);
    }
    if !line.ends_with('\n') && read >= MAXIMUM_LINE_LENGTH {
        return Err(AutomationError::InvalidMessage { reason: "a line is too long".to_owned() });
    }
    Ok(true)
}

#[cfg(test)]
#[path = "../tests/unit/automation_listener.rs"]
mod tests;
