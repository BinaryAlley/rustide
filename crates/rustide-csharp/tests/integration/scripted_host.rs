//! [`ScriptedHost`]: a language host that speaks the protocol in JSON, so that a test can say and read messages whatever types this build has for them.

use std::{
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Write},
    mem,
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use rustide_host_protocol::{MessageToHost, PROTOCOL_VERSION};
use rustide_workspace::{HostConnection, WorkspaceError};
use serde_json::{Value, json};

/// A language host that the test plays. It answers requests for colors by itself, with no colors or with those it was told, and requests to describe a symbol
/// once it was told how, and records everything it is sent; every other request gets the answer that the test gives, whenever it does. Clones play the same
/// host.
#[derive(Clone, Default)]
pub(crate) struct ScriptedHost {
    /// What the test and the threads of the host share.
    state: Arc<Mutex<ScriptedHostState>>,
}

/// What a [`ScriptedHost`] shares with its threads.
#[derive(Default)]
struct ScriptedHostState {
    /// Where the messages of the running host go.
    writer: Option<PipeWriter>,
    /// The messages that came from the application, oldest first, of all hosts that ran.
    received: Vec<Value>,
    /// The ranges of the answers to requests for colors.
    colors: Value,
    /// Whether requests for colors stay without an answer.
    is_holding_colors: bool,
    /// The outcome of every request to describe a symbol, or `None` while they stay without an answer.
    description: Option<Value>,
}

impl ScriptedHostState {
    /// Writes `message` as a line. Nothing happens when no host runs, as when a process has ended.
    fn send(&mut self, message: &Value) -> io::Result<()> {
        let Some(writer) = &mut self.writer else { return Ok(()) };
        writer.write_all(format!("{message}\n").as_bytes())?;
        writer.flush()
    }

    /// Records `message`, and answers it when it asks for colors or for a description that the test gave.
    fn receive(&mut self, message: Value) -> io::Result<()> {
        let colors = (message.get("type") == Some(&json!("classifyRequest")) && !self.is_holding_colors).then(|| {
            let ranges = if self.colors.is_null() { json!([]) } else { self.colors.clone() };
            json!({ "type": "classifyResponse", "body": { "requestId": message.pointer("/body/requestId"), "outcome": { "kind": "classified", "ranges": ranges } } })
        });
        let description = self
            .description
            .as_ref()
            .filter(|_| message.get("type") == Some(&json!("describeSymbolRequest")))
            .map(|outcome| json!({ "type": "describeSymbolResponse", "body": { "requestId": message.pointer("/body/requestId"), "outcome": outcome } }));
        self.received.push(message);
        colors.or(description).map_or(Ok(()), |answer| self.send(&answer))
    }
}

impl ScriptedHost {
    /// Returns whether this build's protocol has the request for unnecessary code. Where it does not, no test can wait for one.
    pub(crate) fn is_unnecessary_code_known() -> bool {
        serde_json::from_value::<MessageToHost>(json!({ "type": "unnecessaryCodeRequest", "body": { "requestId": 1, "path": "a.cs", "version": 1 } })).is_ok()
    }

    /// Returns whether this build's protocol has the request for diagnostics. Where it does not, no test can wait for one.
    pub(crate) fn is_diagnostics_request_known() -> bool {
        serde_json::from_value::<MessageToHost>(json!({ "type": "diagnosticsRequest", "body": { "requestId": 1, "path": "a.cs", "version": 1 } })).is_ok()
    }

    /// Returns whether this build's protocol has the request to format. Where it does not, no test can wait for one.
    pub(crate) fn is_format_request_known() -> bool {
        let style = json!({ "indentSize": 4, "tabSize": 4, "usesTabs": false, "lineEnding": "\n" });
        let body = json!({ "requestId": 1, "path": "a.cs", "version": 1, "scope": { "kind": "document" }, "style": style });
        serde_json::from_value::<MessageToHost>(json!({ "type": "formatRequest", "body": body })).is_ok()
    }

    /// Returns whether this build's protocol has the request to find references. Where it does not, no test can wait for one.
    pub(crate) fn is_find_references_request_known() -> bool {
        let body = json!({ "requestId": 1, "path": "a.cs", "version": 1, "position": 0 });
        serde_json::from_value::<MessageToHost>(json!({ "type": "findReferencesRequest", "body": body })).is_ok()
    }

    /// Returns what starts this host. Each start says at once that the host is ready.
    pub(crate) fn connector(&self) -> impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + use<> + 'static {
        let state = Arc::clone(&self.state);
        move || start(&state).map_err(|error| WorkspaceError::HostStartFailed { reason: error.to_string() })
    }

    /// Gives requests for colors `ranges` as their answer from now on.
    pub(crate) fn color(&self, ranges: Value) {
        self.state.lock().colors = ranges;
    }

    /// Leaves requests for colors without an answer from now on.
    pub(crate) fn hold_colors(&self) {
        self.state.lock().is_holding_colors = true;
    }

    /// Gives requests to describe a symbol `outcome` as their answer from now on, or none.
    pub(crate) fn describe(&self, outcome: Option<Value>) {
        self.state.lock().description = outcome;
    }

    /// Returns the bodies of the messages of the type `message_type` that came so far, oldest first.
    pub(crate) fn received(&self, message_type: &str) -> Vec<Value> {
        let state = self.state.lock();
        state.received.iter().filter(|message| message.get("type") == Some(&json!(message_type))).filter_map(|message| message.get("body").cloned()).collect()
    }

    /// Returns whether the request with the body `request` was cancelled.
    pub(crate) fn is_cancelled(&self, request: &Value) -> bool {
        self.received("cancelRequestNotification").iter().any(|cancellation| cancellation.get("requestId") == request.get("requestId"))
    }

    /// Answers the request for unnecessary code with the body `request`.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the application no longer reads.
    pub(crate) fn answer(&self, request: &Value, outcome: &Value) -> io::Result<()> {
        self.respond("unnecessaryCodeResponse", request, outcome)
    }

    /// Answers the request with the body `request` with a message of the type `message_type`.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the application no longer reads.
    pub(crate) fn respond(&self, message_type: &str, request: &Value, outcome: &Value) -> io::Result<()> {
        self.send(&json!({ "type": message_type, "body": { "requestId": request.get("requestId"), "outcome": outcome } }))
    }

    /// Sends `message` to the application.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the application no longer reads.
    pub(crate) fn send(&self, message: &Value) -> io::Result<()> {
        self.state.lock().send(message)
    }

    /// Ends the running host, as a crash does.
    pub(crate) fn stop(&self) {
        drop(mem::take(&mut self.state.lock().writer));
    }
}

/// Starts a host that shares `state`.
fn start(state: &Arc<Mutex<ScriptedHostState>>) -> io::Result<HostConnection> {
    let (application_reader, host_writer) = io::pipe()?;
    let (host_reader, application_writer) = io::pipe()?;
    let mut shared = state.lock();
    shared.writer = Some(host_writer);
    shared.send(&json!({ "type": "hostReadyNotification", "body": { "protocolVersion": PROTOCOL_VERSION } }))?;
    drop(shared);
    let state = Arc::clone(state);
    thread::spawn(move || read_messages(host_reader, &state));
    Ok(HostConnection { reader: Box::new(BufReader::new(application_reader)), writer: Box::new(application_writer), process: None })
}

/// Hands every message that comes from `reader` to `state`, until the application closes the pipe.
fn read_messages(reader: PipeReader, state: &Mutex<ScriptedHostState>) {
    for line in BufReader::new(reader).lines() {
        let Some(message) = line.ok().and_then(|line| serde_json::from_str(&line).ok()) else { return };
        if state.lock().receive(message).is_err() {
            return;
        }
    }
}
