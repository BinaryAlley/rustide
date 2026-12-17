//! The [`TcpAutomationClient`] type.

use std::{
    io::{self, BufReader, Write as _},
    net::{Ipv4Addr, TcpStream},
};

use parking_lot::Mutex;

use crate::{
    AutomationClient, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse,
    automation_listener::{json_line, read_bounded_line},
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
}

impl AutomationClient for TcpAutomationClient {
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        let disconnected = |error: io::Error| AutomationError::Disconnected { reason: error.to_string() };
        let text = json_line(&request)?;
        let mut connection = self.connection.lock();
        let (reader, writer) = &mut *connection;
        writer.write_all(text.as_bytes()).map_err(disconnected)?;
        let mut line = String::new();
        if !read_bounded_line(reader, &mut line)? {
            return Err(AutomationError::Disconnected { reason: "Rustide closed the connection".to_owned() });
        }
        serde_json::from_str(&line).map_err(|error| AutomationError::InvalidMessage { reason: error.to_string() })
    }
}
