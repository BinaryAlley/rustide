//! The [`MessageFromAdapter`] type.

use serde_json::Value;

/// A message of the Debug Adapter Protocol as the debugger sends it, before its body is read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageFromAdapter {
    /// The answer to a request.
    Response {
        /// The message's own sequence number.
        seq: u64,
        /// The sequence number of the request this answers.
        request_seq: u64,
        /// Whether the debugger did what the request asked.
        success: bool,
        /// The command of the request this answers.
        command: String,
        /// Why the debugger refused, in its own words.
        message: Option<String>,
        /// What the debugger answered.
        body: Option<Value>,
    },
    /// Something that happened in the debugger or the debugged program.
    Event {
        /// The message's own sequence number.
        seq: u64,
        /// The kind of event, as the protocol names it.
        event: String,
        /// What the event says.
        body: Option<Value>,
    },
    /// Something the debugger asks of the client.
    Request {
        /// The message's own sequence number.
        seq: u64,
        /// What the debugger asks for, as the protocol names it.
        command: String,
        /// The arguments of the request.
        arguments: Option<Value>,
    },
}

#[cfg(test)]
#[path = "../tests/unit/message_from_adapter.rs"]
mod tests;
