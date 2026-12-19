//! The [`ConnectRequest`] and [`ConnectResponse`] types.

use std::path::PathBuf;

/// What whoever speaks for an agent says once, as the first line after the token: which folders the agent was given (MCPOPTIONS-059). It can be left out, and
/// the agent was given none then.
///
/// Wire format: `{"type":"connect","body":{"folders":["/work/shared"]}}`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum ConnectRequest {
    /// Says which folders the agent was given.
    Connect {
        /// Their full paths.
        folders: Vec<PathBuf>,
    },
}

/// The answer to a [`ConnectRequest`] that was accepted. One that was not gets an [`crate::AutomationResponse::Error`].
///
/// Wire format: `{"type":"connected"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum ConnectResponse {
    /// The agent may use the folders from now on.
    Connected,
}

#[cfg(test)]
#[path = "../tests/unit/connect_message.rs"]
mod tests;
