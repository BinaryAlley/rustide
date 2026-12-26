//! How messages are framed: one line of JSON each.

use crate::{MessageFromHost, ProtocolError, project_message_check::check_project_message};

/// Returns `message` as one line of JSON, ending with a line feed, ready to write to the other side.
///
/// # Errors
///
/// Returns [`ProtocolError::EncodingFailed`] when the message cannot be written as JSON.
pub fn encode_message_line<Message: serde::Serialize>(message: &Message) -> Result<String, ProtocolError> {
    let mut line = serde_json::to_string(message).map_err(|error| ProtocolError::EncodingFailed { reason: error.to_string() })?;
    line.push('\n');
    Ok(line)
}

/// Reads one line the host wrote. A trailing line feed or carriage return is ignored.
///
/// # Errors
///
/// Returns [`ProtocolError::InvalidMessage`] when the line is not a valid [`MessageFromHost`], or is one about creating projects that is past a limit of
/// [`crate::ProjectMessageLimits`].
pub fn decode_message_from_host(line: &str) -> Result<MessageFromHost, ProtocolError> {
    let message = serde_json::from_str(line.trim_end_matches(['\n', '\r'])).map_err(|error| ProtocolError::InvalidMessage { reason: error.to_string() })?;
    check_project_message(&message)?;
    Ok(message)
}

#[cfg(test)]
#[path = "../tests/unit/message_codec.rs"]
mod tests;
