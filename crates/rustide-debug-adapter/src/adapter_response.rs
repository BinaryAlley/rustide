//! The [`AdapterResponse`] type.

use serde_json::Value;

use crate::{DebugAdapterError, DebuggedThread};

/// What the debugger answered to a request that it did not refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterResponse {
    /// The debugger did what the request asked; its answer holds nothing that Rustide keeps.
    Done,
    /// The threads of the debugged program, as the debugger lists them.
    Threads(Vec<DebuggedThread>),
}

/// The body of the answer to a request for the threads.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadsBody {
    /// The threads of the debugged program.
    threads: Vec<DebuggedThread>,
}

impl AdapterResponse {
    /// Reads the answer to a request with the command `command` from the `body` of the debugger's response.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the body is not what the protocol gives for the command.
    pub fn decode(command: &str, body: Option<Value>) -> Result<Self, DebugAdapterError> {
        if command != "threads" {
            return Ok(Self::Done);
        }
        let body = body.ok_or_else(|| DebugAdapterError::MalformedMessage { reason: "the answer to threads has no body".to_owned() })?;
        let listed: ThreadsBody =
            serde_json::from_value(body).map_err(|error| DebugAdapterError::MalformedMessage { reason: format!("the answer to threads: {error}") })?;
        Ok(Self::Threads(listed.threads))
    }
}

#[cfg(test)]
#[path = "../tests/unit/adapter_response.rs"]
mod tests;
