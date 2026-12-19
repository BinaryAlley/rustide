//! The automation interface: run any command and read any registered state, in process or from another process.
//!
//! Requests and responses are [`AutomationRequest`] and [`AutomationResponse`], written as one JSON object per line
//! between processes, after a first one that can say which folders the agent was given. The MCP server of `rustide-cli` turns them into tools (AGENTS.md rules
//! 61 to 63).

mod agent_access_description;
mod automation_client;
mod automation_endpoint;
mod automation_error;
mod automation_host;
mod automation_listener;
mod automation_request;
mod automation_response;
mod channel_automation_client;
mod command_description;
mod connect_message;
mod parameter_description;
mod permission_description;
mod state_description;
mod tcp_automation_client;

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

pub use agent_access_description::AgentAccessDescription;
pub use automation_client::AutomationClient;
pub use automation_endpoint::AutomationEndpoint;
pub use automation_error::AutomationError;
pub use automation_host::answer_request;
pub use automation_listener::{AutomationListener, listen_for_automation};
pub use automation_request::AutomationRequest;
pub use automation_response::{AutomationResponse, RunOutcome};
pub use channel_automation_client::{ChannelAutomationClient, start_automation};
pub use command_description::CommandDescription;
pub use parameter_description::{ParameterDescription, ParameterType};
pub use permission_description::{ArgumentValues, PermissionDescription};
pub use state_description::StateDescription;
pub use tcp_automation_client::TcpAutomationClient;
