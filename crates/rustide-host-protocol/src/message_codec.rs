//! How messages are framed: one line of JSON each.

use serde::Deserialize;

use crate::{MessageFromHost, ProtocolError, package_message_check::check_package_message, project_message_check::check_project_message};

/// The most lists and objects that lie inside each other in a line that is read: three for each step of the deepest plan of an expression, and some for the
/// message around it (EXPREAD-013).
const MAXIMUM_NESTING: usize = 320;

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
/// Returns [`ProtocolError::InvalidMessage`] when the line is not a valid [`MessageFromHost`], or has more than 320 lists and objects inside each other, or
/// is one about creating projects that is past a limit of [`crate::ProjectMessageLimits`], or one about packages that is past a limit of
/// [`crate::PackageMessageLimits`] or has an address with an account in it.
pub fn decode_message_from_host(line: &str) -> Result<MessageFromHost, ProtocolError> {
    if is_nested_too_deeply(line) {
        return Err(ProtocolError::InvalidMessage { reason: format!("more than {MAXIMUM_NESTING} lists and objects inside each other") });
    }
    // The parser calls itself for each level. Its own limit of 128 is too low for the plan of an expression, and the check above takes its place.
    let mut parser = serde_json::Deserializer::from_str(line.trim_end_matches(['\n', '\r']));
    parser.disable_recursion_limit();
    let message = MessageFromHost::deserialize(&mut parser).and_then(|message| parser.end().map(|()| message)).map_err(|error| invalid_message(&error))?;
    check_project_message(&message)?;
    check_package_message(&message)?;
    Ok(message)
}

/// Returns the error for a line that the parser refused.
fn invalid_message(error: &serde_json::Error) -> ProtocolError {
    ProtocolError::InvalidMessage { reason: error.to_string() }
}

/// Returns whether more than [`MAXIMUM_NESTING`] lists and objects lie inside each other in `line`. Brackets in texts do not count.
fn is_nested_too_deeply(line: &str) -> bool {
    let mut depth: usize = 0;
    let mut is_in_text = false;
    let mut is_escaped = false;
    line.bytes().any(|byte| {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' if is_in_text => is_escaped = true,
            b'"' => is_in_text = !is_in_text,
            b'[' | b'{' if !is_in_text => depth = depth.saturating_add(1),
            b']' | b'}' if !is_in_text => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > MAXIMUM_NESTING
    })
}

#[cfg(test)]
#[path = "../tests/unit/message_codec.rs"]
mod tests;
