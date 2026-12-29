//! The console window of a debugged program: what Rustide, the console host and the startup hook say to each other, and Rustide's end of it.
//!
//! The debugger starts the program, and the program moves into the window of the console host before any of its own code runs (DEBUGRUN-140 to
//! DEBUGRUN-149). The host and the hook connect to Rustide over a named pipe that belongs to one window.

mod console_conversation;
mod console_event;
mod console_gate;
mod console_limits;
mod console_link;
mod console_screen;
mod console_secret;
mod console_server;
mod console_window;
mod console_window_opener;
mod error;
mod expected_secrets;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod hook_environment;
mod hook_step;
mod host_conversation;
mod json_lines;
mod message_from_console;
mod message_to_console_host;

pub use console_conversation::ConsoleConversation;
pub use console_event::ConsoleEvent;
pub use console_gate::ConsoleGate;
pub use console_limits::{CONSOLE_PROTOCOL_VERSION, MAXIMUM_GREETING_LENGTH, MAXIMUM_MESSAGE_LENGTH, MAXIMUM_SCREEN_LINE_LENGTH, MAXIMUM_SCREEN_LINES};
pub use console_screen::ConsoleScreen;
pub use console_secret::ConsoleSecret;
pub use console_server::ConsoleServer;
pub use console_window::ConsoleWindow;
pub use console_window_opener::{CONSOLE_COMMAND, ConsoleWindowOpener, DEBUGGED_FLAG};
pub use error::ConsoleError;
pub use hook_environment::{
    CONSOLE_PIPE_VARIABLE, CONSOLE_PROCESS_VARIABLE, CONSOLE_SECRET_VARIABLE, HOOK_SEPARATOR, STARTUP_HOOKS_VARIABLE, hook_environment,
};
pub use hook_step::HookStep;
pub use host_conversation::HostConversation;
pub use message_from_console::MessageFromConsole;
pub use message_to_console_host::MessageToConsoleHost;
