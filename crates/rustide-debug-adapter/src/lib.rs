//! The client of the debugger: the Debug Adapter Protocol messages that Rustide uses, how they are framed, and the connection to the debugger's process.

mod adapter_breakpoint_id;
mod adapter_connection;
mod adapter_request;
mod adapter_response;
mod breakpoint_line;
mod breakpoint_status;
mod call_frame;
mod call_frame_id;
mod debug_adapter_client;
mod debug_adapter_event;
mod debug_adapter_launch_options;
mod debugged_thread;
mod debugged_thread_id;
mod debugged_variable;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod launch_request;
mod message_codec;
mod message_from_adapter;
mod output_category;
mod pause_reason;
mod pending_adapter_response;
mod source_file;
mod variable_scope;
mod variable_set_id;

pub use adapter_breakpoint_id::AdapterBreakpointId;
pub use adapter_connection::AdapterConnection;
pub use adapter_request::AdapterRequest;
pub use adapter_response::AdapterResponse;
pub use breakpoint_line::BreakpointLine;
pub use breakpoint_status::BreakpointStatus;
pub use call_frame::CallFrame;
pub use call_frame_id::CallFrameId;
pub use debug_adapter_client::{ANSWER_TIME_LIMIT, DebugAdapterClient};
pub use debug_adapter_event::DebugAdapterEvent;
pub use debug_adapter_launch_options::DebugAdapterLaunchOptions;
pub use debugged_thread::DebuggedThread;
pub use debugged_thread_id::DebuggedThreadId;
pub use debugged_variable::DebuggedVariable;
pub use error::DebugAdapterError;
pub use launch_request::LaunchRequest;
pub use message_codec::{MAXIMUM_MESSAGE_LENGTH, decode_message, encode_refusal, encode_request, read_adapter_message, write_adapter_message};
pub use message_from_adapter::MessageFromAdapter;
pub use output_category::OutputCategory;
pub use pause_reason::PauseReason;
pub use pending_adapter_response::PendingAdapterResponse;
pub use source_file::SourceFile;
pub use variable_scope::VariableScope;
pub use variable_set_id::VariableSetId;
