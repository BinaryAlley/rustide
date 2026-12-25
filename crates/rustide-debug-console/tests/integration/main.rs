//! Integration tests for the public API of `rustide-debug-console`.

#[cfg(windows)]
mod console_server;
#[cfg(windows)]
mod console_window_opener;
mod hostile_input;
mod running_message;
