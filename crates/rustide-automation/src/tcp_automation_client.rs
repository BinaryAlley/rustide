//! The [`TcpAutomationClient`] type.

use std::{
    io::{self, BufReader, Write as _},
    net::{Ipv4Addr, TcpStream},
    path::PathBuf,
};

use parking_lot::Mutex;

use crate::{
    AutomationClient, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse,
    automation_listener::{json_line, read_bounded_line},
    connect_message::{ConnectRequest, ConnectResponse},
};

/// An [`AutomationClient`] for a desktop Rustide running in another process, reached through its
/// [`AutomationEndpoint`].
#[derive(Debug)]
pub struct TcpAutomationClient {
    /// The connection: what reads answers and what writes requests.
    connection: Mutex<(BufReader<TcpStream>, TcpStream)>,
}

impl TcpAutomationClient {
    /// Connects to the Rustide listening at `endpoint` and presents its token.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when nothing listens there.
    pub fn connect(endpoint: &AutomationEndpoint) -> Result<Self, AutomationError> {
        let failed = |error: io::Error| AutomationError::ConnectionFailed { reason: error.to_string() };
        let mut writer = TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port)).map_err(failed)?;
        let reader = BufReader::new(writer.try_clone().map_err(failed)?);
        writer.write_all(format!("{}\n", endpoint.token).as_bytes()).map_err(failed)?;
        Ok(Self { connection: Mutex::new((reader, writer)) })
    }

    /// Sends `message` as one line and returns the line that answers it.
    fn exchange(&self, message: &impl serde::Serialize) -> Result<String, AutomationError> {
        let disconnected = |error: io::Error| AutomationError::Disconnected { reason: error.to_string() };
        let text = json_line(message)?;
        let mut connection = self.connection.lock();
        let (reader, writer) = &mut *connection;
        writer.write_all(text.as_bytes()).map_err(disconnected)?;
        let mut line = String::new();
        if !read_bounded_line(reader, &mut line)? {
            return Err(AutomationError::Disconnected { reason: "Rustide closed the connection".to_owned() });
        }
        Ok(line)
    }
}

impl AutomationClient for TcpAutomationClient {
    fn announce_folders(&self, folders: &[PathBuf]) -> Result<(), AutomationError> {
        let line = self.exchange(&ConnectRequest::Connect { folders: folders.to_vec() })?;
        if serde_json::from_str::<ConnectResponse>(&line).is_ok() {
            return Ok(());
        }
        match serde_json::from_str(&line) {
            Ok(AutomationResponse::Error { message }) => Err(AutomationError::FoldersRefused { reason: message }),
            Ok(_) => Err(AutomationError::InvalidMessage { reason: "the folders got the answer to something else".to_owned() }),
            Err(error) => Err(AutomationError::InvalidMessage { reason: error.to_string() }),
        }
    }

    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        serde_json::from_str(&self.exchange(&request)?).map_err(|error| AutomationError::InvalidMessage { reason: error.to_string() })
    }
}
