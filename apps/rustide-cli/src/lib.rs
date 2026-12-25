//! The Rustide command-line app: `rustide-cli mcp` serves Rustide to AI agents over the Model Context Protocol, and `rustide-cli console` runs a console
//! program that Rustide starts.

mod automation_toolset;
mod cli_arguments;
mod console_host;
mod debugged_console_host;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod line_reader;
mod mcp_server;
mod mcp_session;
mod path_policy;
mod tool_definition;
mod tool_name;
mod tool_result;

pub use cli_arguments::{CliArguments, USAGE};
pub use console_host::{host_console_program, run_console_host};
pub use error::McpServerError;
pub use mcp_server::serve_mcp;
pub use mcp_session::{serve_attached_mcp, start_headless_mcp};
