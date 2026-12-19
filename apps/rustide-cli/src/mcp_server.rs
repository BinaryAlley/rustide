//! The [`McpServer`] type and [`serve_mcp`], the MCP server's entry point.

use std::{
    fmt,
    io::{BufRead, Write},
    path::PathBuf,
};

use rustide_automation::AutomationClient;
use serde_json::{Map, Value, json};

use crate::{
    automation_toolset::AutomationToolset,
    error::{JsonRpcError, McpServerError},
    line_reader::{Line, LineReader},
    tool_definition::ToolDefinition,
};

/// The latest MCP protocol version the server speaks, which it answers with when a client asks for one it does not.
const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";
/// Every MCP protocol version the server speaks.
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 2] = [LATEST_PROTOCOL_VERSION, "2025-03-26"];
/// The most bytes one message may have. A longer line is answered with an error and skipped, so a client cannot
/// make the server hold an unbounded line in memory.
const MAXIMUM_MESSAGE_LENGTH: usize = 16 * 1024 * 1024;
/// What the server tells agents about itself when they connect.
const INSTRUCTIONS: &str = "This server drives a running Rustide, an IDE for C# and .NET. Every command a person can run in Rustide is a \
                            tool named command_ followed by the command's identifier, and every piece of state a person can see is a \
                            tool named state_ followed by the state's identifier, which returns that state as JSON. Commands run as if \
                            a person chose them. Path arguments must be absolute and inside the open solution's folder or a folder \
                            this server was started with.";

/// A Model Context Protocol server that serves a running Rustide to AI agents (AGENTS.md rules 61 to 63).
///
/// It speaks JSON-RPC 2.0, one message per line, as the MCP stdio transport defines, and answers `initialize`,
/// `ping`, `tools/list` and `tools/call`. Its tools are generated from the commands and states Rustide registers.
pub(crate) struct McpServer<'client> {
    /// The tools, and the connection to Rustide behind them.
    toolset: AutomationToolset<'client>,
}

impl<'client> McpServer<'client> {
    /// Creates a server for the Rustide behind `client`, which lets agents access paths inside `allowed_folders` and
    /// the open solution's folder.
    pub(crate) fn new(client: &'client dyn AutomationClient, allowed_folders: &[PathBuf]) -> Self {
        Self { toolset: AutomationToolset::new(client, allowed_folders) }
    }

    /// Answers every message read from `input` on `output`, one line each, until `input` ends.
    ///
    /// # Errors
    ///
    /// Returns an [`McpServerError`] when reading `input` or writing `output` fails.
    pub(crate) fn serve(&self, input: impl BufRead, mut output: impl Write) -> Result<(), McpServerError> {
        let mut reader = LineReader::new(input, MAXIMUM_MESSAGE_LENGTH);
        while let Some(line) = reader.next_line().map_err(|source| McpServerError::ReadFailed { source })? {
            let _exchange = self.toolset.begin_exchange();
            let answer = match line {
                Line::Complete(bytes) => self.answer_line(&bytes),
                Line::TooLong => Some(error_response(
                    &Value::Null,
                    &JsonRpcError::InvalidRequest { reason: format!("the message is longer than the limit of {MAXIMUM_MESSAGE_LENGTH} bytes") },
                )),
            };
            if let Some(answer) = answer {
                // The compact form of a JSON value has no line breaks, so the answer stays on one line.
                writeln!(output, "{answer}").and_then(|()| output.flush()).map_err(|source| McpServerError::WriteFailed { source })?;
            }
        }
        Ok(())
    }

    /// Returns the answer to one line of input: a response, an array of responses to a batch, or `None` when nothing
    /// must be answered.
    pub(crate) fn answer_line(&self, line: &[u8]) -> Option<Value> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        match serde_json::from_slice::<Value>(line) {
            Ok(Value::Array(messages)) => self.answer_batch(messages),
            Ok(message) => self.answer_message(message),
            Err(error) => Some(error_response(&Value::Null, &JsonRpcError::ParseError { reason: error.to_string() })),
        }
    }

    /// Returns the answers to a JSON-RPC batch, which protocol version 2025-03-26 requires servers to accept, or
    /// `None` when it held only notifications.
    fn answer_batch(&self, messages: Vec<Value>) -> Option<Value> {
        if messages.is_empty() {
            return Some(error_response(&Value::Null, &JsonRpcError::InvalidRequest { reason: "the batch is empty".to_owned() }));
        }
        let answers: Vec<Value> = messages.into_iter().filter_map(|message| self.answer_message(message)).collect();
        (!answers.is_empty()).then_some(Value::Array(answers))
    }

    /// Returns the answer to one JSON-RPC message, or `None` for a notification or a response, which get no answer.
    fn answer_message(&self, message: Value) -> Option<Value> {
        let Value::Object(mut fields) = message else {
            return Some(error_response(&Value::Null, &JsonRpcError::InvalidRequest { reason: "a message must be a JSON object".to_owned() }));
        };
        let id = fields.remove("id");
        let response_id = id.clone().filter(is_valid_id).unwrap_or(Value::Null);
        if !fields.contains_key("method") && (fields.contains_key("result") || fields.contains_key("error")) {
            // This server sends no requests, so a response from the client answers nothing.
            tracing::debug!("ignored a response from the client");
            return None;
        }
        if fields.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error_response(&response_id, &JsonRpcError::InvalidRequest { reason: "jsonrpc must be \"2.0\"".to_owned() }));
        }
        let Some(Value::String(method)) = fields.remove("method") else {
            return Some(error_response(&response_id, &JsonRpcError::InvalidRequest { reason: "method must be a string".to_owned() }));
        };
        let Some(id) = id else {
            // Notifications, such as notifications/initialized, need no action and must not be answered.
            tracing::debug!(method, "received a notification");
            return None;
        };
        if !is_valid_id(&id) {
            return Some(error_response(&Value::Null, &JsonRpcError::InvalidRequest { reason: "id must be a string or an integer".to_owned() }));
        }
        let result = match fields.remove("params") {
            None => self.dispatch(&method, &Map::new()),
            Some(Value::Object(params)) => self.dispatch(&method, &params),
            Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_)) => {
                Err(JsonRpcError::InvalidParams { reason: "params must be an object".to_owned() })
            }
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => error_response(&id, &error),
        })
    }

    /// Returns the result of the request `method` with `params`.
    fn dispatch(&self, method: &str, params: &Map<String, Value>) -> Result<Value, JsonRpcError> {
        match method {
            "initialize" => initialize(params),
            "ping" => Ok(json!({})),
            "tools/list" => self.list_tools(params),
            "tools/call" => self.call_tool(params),
            _ => Err(JsonRpcError::MethodNotFound { method: method.to_owned() }),
        }
    }

    /// Returns the result of `tools/list`: every tool, on one page.
    fn list_tools(&self, params: &Map<String, Value>) -> Result<Value, JsonRpcError> {
        if params.contains_key("cursor") {
            // Every tool is listed on the first page, so no cursor this server gave out can come back.
            return Err(JsonRpcError::InvalidParams { reason: "unknown cursor".to_owned() });
        }
        let tools: Vec<Value> = self.toolset.list()?.iter().map(ToolDefinition::to_json).collect();
        Ok(json!({ "tools": tools }))
    }

    /// Returns the result of `tools/call`.
    fn call_tool(&self, params: &Map<String, Value>) -> Result<Value, JsonRpcError> {
        let Some(Value::String(name)) = params.get("name") else {
            return Err(JsonRpcError::InvalidParams { reason: "name must be a string".to_owned() });
        };
        let empty_arguments = Map::new();
        let arguments = match params.get("arguments") {
            None => &empty_arguments,
            Some(Value::Object(arguments)) => arguments,
            Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_)) => {
                return Err(JsonRpcError::InvalidParams { reason: "arguments must be an object".to_owned() });
            }
        };
        Ok(self.toolset.call(name, arguments)?.to_json())
    }
}

impl fmt::Debug for McpServer<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("McpServer").field("toolset", &self.toolset).finish()
    }
}

/// Serves the Rustide behind `client` to an AI agent over the Model Context Protocol, reading messages from `input`
/// and writing answers to `output`, one JSON-RPC message per line, until `input` ends.
///
/// Tools are generated from the commands and states the running Rustide registers. Path arguments are refused
/// unless they are absolute and lie inside one of `allowed_folders` or the open solution's folder. Rustide is told about
/// `allowed_folders` before any message is read, so it refuses files outside however they are named (MCPOPTIONS-059).
///
/// # Errors
///
/// Returns an [`McpServerError`] when Rustide does not accept one of `allowed_folders`, which it then names, before anything is
/// read, and when reading `input` or writing `output` fails. Malformed or hostile messages
/// never end the server: they are answered with JSON-RPC errors.
pub fn serve_mcp(input: impl BufRead, output: impl Write, client: &dyn AutomationClient, allowed_folders: &[PathBuf]) -> Result<(), McpServerError> {
    client.announce_folders(allowed_folders)?;
    McpServer::new(client, allowed_folders).serve(input, output)
}

/// Returns the result of `initialize`: the protocol version, the server's capabilities and its description.
///
/// The version is the one the client asked for when the server speaks it, and the server's latest otherwise.
fn initialize(params: &Map<String, Value>) -> Result<Value, JsonRpcError> {
    let Some(requested_version) = params.get("protocolVersion").and_then(Value::as_str) else {
        return Err(JsonRpcError::InvalidParams { reason: "protocolVersion must be a string".to_owned() });
    };
    let protocol_version = SUPPORTED_PROTOCOL_VERSIONS.into_iter().find(|version| *version == requested_version).unwrap_or(LATEST_PROTOCOL_VERSION);
    Ok(json!({
        "protocolVersion": protocol_version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "rustide", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    }))
}

/// Returns whether `id` can identify a request: MCP allows a string or an integer, never `null`.
fn is_valid_id(id: &Value) -> bool {
    match id {
        Value::String(_) => true,
        Value::Number(number) => number.is_i64() || number.is_u64(),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => false,
    }
}

/// Returns the JSON-RPC response that reports `error` for the request `id`.
fn error_response(id: &Value, error: &JsonRpcError) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": error.to_json() })
}

#[cfg(test)]
#[path = "../tests/unit/mcp_server.rs"]
mod tests;
