//! [`listen_for_automation`]: serves automation requests to other processes over the loopback interface.

use std::{
    io::{self, BufRead, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, TcpListener, TcpStream},
    thread,
};

use crate::{
    AutomationClient, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse, ChannelAutomationClient,
    channel_automation_client::already_said,
    connect_message::{ConnectRequest, ConnectResponse},
};

/// The longest line accepted from a client, in bytes. Longer lines end the connection.
pub(crate) const MAXIMUM_LINE_LENGTH: usize = 16 * 1024 * 1024;

/// Starts listening on a free loopback port and serves each connection on its own thread, passing requests to
/// `client`, each connection as an agent of its own. A connection must send the endpoint's token as its first line. The next one can say
/// which folders the agent was given, `{"type":"connect","body":{"folders":["/work/shared"]}}`, and is answered by `{"type":"connected"}` or
/// an [`AutomationResponse::Error`] (MCPOPTIONS-059). Every other line is one [`AutomationRequest`] in JSON, answered by one line holding an
/// [`AutomationResponse`]. Returns the endpoint to publish.
///
/// # Errors
///
/// Returns [`AutomationError::ConnectionFailed`] when no port can be opened.
pub fn listen_for_automation(client: ChannelAutomationClient) -> Result<AutomationEndpoint, AutomationError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| AutomationError::ConnectionFailed { reason: error.to_string() })?;
    let port = listener.local_addr().map_err(|error| AutomationError::ConnectionFailed { reason: error.to_string() })?.port();
    let endpoint = AutomationEndpoint::new(port);
    let token = endpoint.token.clone();
    thread::Builder::new()
        .name("automation-listener".to_owned())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let connection_client = client.new_connection();
                let connection_token = token.clone();
                let spawned = thread::Builder::new().name("automation-connection".to_owned()).spawn(move || {
                    if let Err(error) = serve_connection(stream, &connection_token, &connection_client) {
                        tracing::debug!(%error, "an automation connection ended");
                    }
                });
                if let Err(error) = spawned {
                    tracing::warn!(%error, "an automation connection could not be served");
                }
            }
        })
        .map_err(|error| AutomationError::ConnectionFailed { reason: error.to_string() })?;
    Ok(endpoint)
}

/// Serves one connection until it closes, sends a line that is too long, or presents a wrong token.
fn serve_connection(stream: TcpStream, token: &str, client: &dyn AutomationClient) -> Result<(), AutomationError> {
    let disconnected = |error: io::Error| AutomationError::Disconnected { reason: error.to_string() };
    let mut writer = stream.try_clone().map_err(disconnected)?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if !read_bounded_line(&mut reader, &mut line)? || line.trim_end() != token {
        return Err(AutomationError::ConnectionFailed { reason: "the client did not present the token".to_owned() });
    }
    let mut is_first = true;
    loop {
        line.clear();
        if !read_bounded_line(&mut reader, &mut line)? {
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
