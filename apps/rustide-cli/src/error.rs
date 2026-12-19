//! The [`McpServerError`] and [`JsonRpcError`] types.

use std::io;

use rustide_automation::AutomationError;
use serde_json::{Value, json};

/// Why the MCP server stopped before its input ended.
#[derive(Debug, thiserror::Error)]
pub enum McpServerError {
    /// Rustide was not told which folders the agent was given.
    #[error("{source}")]
    FoldersRefused {
        /// Why, with the folder's name when it is about one of them.
        #[from]
        source: AutomationError,
    },
    /// Reading the next message from the input failed.
    #[error("cannot read the next message: {source}")]
    ReadFailed {
        /// The failure the input reported.
        source: io::Error,
    },
    /// Writing a response to the output failed.
    #[error("cannot write a response: {source}")]
    WriteFailed {
        /// The failure the output reported.
        source: io::Error,
    },
}

/// Why the MCP server answers a message with a JSON-RPC error instead of a result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum JsonRpcError {
    /// The message is not valid JSON.
    #[error("the message is not valid JSON: {reason}")]
    ParseError {
        /// What the JSON parser reported.
        reason: String,
    },
    /// The message is JSON, but not a valid JSON-RPC request.
    #[error("invalid request: {reason}")]
    InvalidRequest {
        /// What is wrong with the request.
        reason: String,
    },
    /// The server has no method with this name.
    #[error("unknown method {method}")]
    MethodNotFound {
        /// The method the request named.
        method: String,
    },
    /// The method exists, but its parameters are missing or wrong.
    #[error("invalid parameters: {reason}")]
    InvalidParams {
        /// What is wrong with the parameters.
        reason: String,
    },
    /// The server could not answer a valid request.
    #[error("internal error: {reason}")]
    InternalError {
        /// What went wrong.
        reason: String,
    },
}

impl JsonRpcError {
    /// Returns the error code JSON-RPC 2.0 assigns to this kind of error.
    pub(crate) const fn code(&self) -> i64 {
        match self {
            Self::ParseError { .. } => -32_700,
            Self::InvalidRequest { .. } => -32_600,
            Self::MethodNotFound { .. } => -32_601,
            Self::InvalidParams { .. } => -32_602,
            Self::InternalError { .. } => -32_603,
        }
    }

    /// Returns the JSON-RPC error object: the code and this error's message.
    pub(crate) fn to_json(&self) -> Value {
        json!({ "code": self.code(), "message": self.to_string() })
    }
}

#[cfg(test)]
#[path = "../tests/unit/error.rs"]
mod tests;
