//! The [`AdapterResponse`] type.

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{BreakpointStatus, CallFrame, DebugAdapterError, DebuggedThread};

/// What the debugger answered to a request that it did not refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterResponse {
    /// The debugger did what the request asked; its answer holds nothing that Rustide keeps.
    Done,
    /// The threads of the debugged program, as the debugger lists them.
    Threads(Vec<DebuggedThread>),
    /// Frames on the call stack of a paused thread, the newest first.
    Frames {
        /// The frames that were asked for.
        frames: Vec<CallFrame>,
        /// How many frames the call stack has, when the debugger tells it.
        total_count: Option<u64>,
    },
    /// What the debugger says about each breakpoint of a source file that it was told, in the order in which it was told them.
    Breakpoints(Vec<BreakpointStatus>),
}

/// The body of the answer to the breakpoints of a source file.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BreakpointsBody {
    /// What the debugger says about each breakpoint.
    breakpoints: Vec<BreakpointStatus>,
}

/// The body of the answer to a request for the threads.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadsBody {
    /// The threads of the debugged program.
    threads: Vec<DebuggedThread>,
}

/// The body of the answer to a request for frames.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StackTraceBody {
    /// The frames that were asked for.
    stack_frames: Vec<CallFrame>,
    /// How many frames the call stack has.
    #[serde(default)]
    total_frames: Option<u64>,
}

impl AdapterResponse {
    /// Reads the answer to a request with the command `command` from the `body` of the debugger's response.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the body is not what the protocol gives for the command.
    pub fn decode(command: &str, body: Option<Value>) -> Result<Self, DebugAdapterError> {
        match command {
            "threads" => {
                let listed: ThreadsBody = read_body(command, body)?;
                Ok(Self::Threads(listed.threads))
            }
            "stackTrace" => {
                let listed: StackTraceBody = read_body(command, body)?;
                Ok(Self::Frames { frames: listed.stack_frames, total_count: listed.total_frames })
            }
            "setBreakpoints" => {
                let listed: BreakpointsBody = read_body(command, body)?;
                Ok(Self::Breakpoints(listed.breakpoints))
            }
            _ => Ok(Self::Done),
        }
    }
}

/// Reads `body`, the body of the answer to a request with the command `command`, as a `T`.
///
/// # Errors
///
/// Returns [`DebugAdapterError::MalformedMessage`] when there is no body, or when it is not what the protocol gives for the command.
fn read_body<T: DeserializeOwned>(command: &str, body: Option<Value>) -> Result<T, DebugAdapterError> {
    let body = body.ok_or_else(|| DebugAdapterError::MalformedMessage { reason: format!("the answer to {command} has no body") })?;
    serde_json::from_value(body).map_err(|error| DebugAdapterError::MalformedMessage { reason: format!("the answer to {command}: {error}") })
}

#[cfg(test)]
#[path = "../tests/unit/adapter_response.rs"]
mod tests;
