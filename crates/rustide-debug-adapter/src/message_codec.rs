//! How messages of the Debug Adapter Protocol are framed and written.

use std::io::{BufRead, Read, Write};

use crate::{AdapterRequest, DebugAdapterError, MessageFromAdapter};

/// The longest message that is read from the debugger, in bytes (DEBUGRUN-026).
pub const MAXIMUM_MESSAGE_LENGTH: u64 = 16 * 1024 * 1024;

/// The longest line of a header that is read, in bytes, with its line end.
const MAXIMUM_HEADER_LINE_LENGTH: u64 = 256;

/// The name of the only header field the protocol has, with what separates it from its value.
const CONTENT_LENGTH: &str = "Content-Length: ";

/// A request as it is written: the request's own fields behind the fields every message has.
#[derive(serde::Serialize)]
struct RequestEnvelope<'request> {
    /// The message's sequence number.
    seq: u64,
    /// The kind of message.
    r#type: &'static str,
    /// The command and its arguments.
    #[serde(flatten)]
    request: &'request AdapterRequest,
}

/// The answer that refuses a request of the debugger, as it is written.
#[derive(serde::Serialize)]
struct RefusalEnvelope<'command> {
    /// The message's sequence number.
    seq: u64,
    /// The kind of message.
    r#type: &'static str,
    /// The sequence number of the refused request.
    request_seq: u64,
    /// Whether the request was done.
    success: bool,
    /// The command of the refused request.
    command: &'command str,
    /// Why the request was refused.
    message: &'static str,
}

/// Reads one message from `reader`: its header, then as many bytes as the header announces. Returns `None` when the stream ends before a header starts.
///
/// Nothing is set aside for a message before its bytes arrive, so a header that announces much and delivers little costs little.
///
/// # Errors
///
/// Returns a [`DebugAdapterError`] when the header is not valid, announces more than [`MAXIMUM_MESSAGE_LENGTH`], or the stream ends or fails inside a message.
pub fn read_adapter_message(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>, DebugAdapterError> {
    let mut announced: Option<u64> = None;
    let mut is_inside_header = false;
    loop {
        let Some(line) = read_header_line(reader, is_inside_header)? else { return Ok(None) };
        is_inside_header = true;
        if line.is_empty() {
            break;
        }
        if announced.is_some() {
            return Err(malformed_header("more than one field"));
        }
        announced = Some(parse_content_length(&line)?);
    }
    let length = announced.ok_or_else(|| malformed_header("no Content-Length field"))?;
    if length > MAXIMUM_MESSAGE_LENGTH {
        return Err(DebugAdapterError::MessageTooLarge { length, maximum: MAXIMUM_MESSAGE_LENGTH });
    }
    let mut body = Vec::new();
    reader.by_ref().take(length).read_to_end(&mut body).map_err(|error| DebugAdapterError::ConnectionFailed { reason: error.to_string() })?;
    if u64::try_from(body.len()).ok() != Some(length) {
        return Err(DebugAdapterError::ConnectionFailed { reason: "the stream ended inside a message".to_owned() });
    }
    Ok(Some(body))
}

/// Writes `body` to `writer` as one message behind its header, and flushes.
///
/// # Errors
///
/// Returns [`DebugAdapterError::ConnectionFailed`] when the write fails.
pub fn write_adapter_message(writer: &mut impl Write, body: &[u8]) -> Result<(), DebugAdapterError> {
    let written = write!(writer, "{CONTENT_LENGTH}{}\r\n\r\n", body.len()).and_then(|()| writer.write_all(body)).and_then(|()| writer.flush());
    written.map_err(|error| DebugAdapterError::ConnectionFailed { reason: error.to_string() })
}

/// Returns the body of the message that sends `request` with the sequence number `sequence`.
///
/// # Errors
///
/// Returns [`DebugAdapterError::MalformedMessage`] when the request cannot be written as JSON.
pub fn encode_request(sequence: u64, request: &AdapterRequest) -> Result<Vec<u8>, DebugAdapterError> {
    serde_json::to_vec(&RequestEnvelope { seq: sequence, r#type: "request", request }).map_err(|error| malformed_message(&error))
}

/// Returns the body of the message with the sequence number `sequence` that refuses the debugger's own request `request_sequence` for `command`.
///
/// # Errors
///
/// Returns [`DebugAdapterError::MalformedMessage`] when the answer cannot be written as JSON.
pub fn encode_refusal(sequence: u64, request_sequence: u64, command: &str) -> Result<Vec<u8>, DebugAdapterError> {
    let refusal = RefusalEnvelope { seq: sequence, r#type: "response", request_seq: request_sequence, success: false, command, message: "not supported" };
    serde_json::to_vec(&refusal).map_err(|error| malformed_message(&error))
}

/// Reads the message in `body`.
///
/// # Errors
///
/// Returns [`DebugAdapterError::MalformedMessage`] when the bytes are not a message of the protocol.
pub fn decode_message(body: &[u8]) -> Result<MessageFromAdapter, DebugAdapterError> {
    serde_json::from_slice(body).map_err(|error| malformed_message(&error))
}

/// Reads one line of a header from `reader` and returns it without its line end. Returns `None` when the stream ends before the header starts, which
/// `is_inside_header` rules out.
fn read_header_line(reader: &mut impl BufRead, is_inside_header: bool) -> Result<Option<String>, DebugAdapterError> {
    let mut line = Vec::new();
    let read = reader.by_ref().take(MAXIMUM_HEADER_LINE_LENGTH).read_until(b'\n', &mut line);
    read.map_err(|error| DebugAdapterError::ConnectionFailed { reason: error.to_string() })?;
    if line.is_empty() && !is_inside_header {
        return Ok(None);
    }
    if line.pop() != Some(b'\n') {
        // The line that was cut off is one byte shorter now, or empty.
        let is_cut_off = u64::try_from(line.len()).is_ok_and(|length| length.saturating_add(1) >= MAXIMUM_HEADER_LINE_LENGTH);
        return Err(if is_cut_off {
            malformed_header("a line that is longer than a header's")
        } else {
            DebugAdapterError::ConnectionFailed { reason: "the stream ended inside a header".to_owned() }
        });
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8(line).map(Some).map_err(|_| malformed_header("a line that is not UTF-8"))
}

/// Returns the length that the header line `line` announces.
fn parse_content_length(line: &str) -> Result<u64, DebugAdapterError> {
    let digits = line.strip_prefix(CONTENT_LENGTH).ok_or_else(|| malformed_header("a field other than Content-Length"))?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(malformed_header("a length that is not a number"));
    }
    digits.parse().map_err(|_| malformed_header("a length that is too large to count"))
}

/// Returns the error for a header with `reason` wrong with it.
fn malformed_header(reason: &str) -> DebugAdapterError {
    DebugAdapterError::MalformedHeader { reason: reason.to_owned() }
}

/// Returns the error for a message that `error` says is not valid JSON of the protocol.
fn malformed_message(error: &serde_json::Error) -> DebugAdapterError {
    DebugAdapterError::MalformedMessage { reason: error.to_string() }
}

#[cfg(test)]
#[path = "../tests/unit/message_codec.rs"]
mod tests;
