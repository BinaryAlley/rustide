//! Operating system calls that differ between Windows, Linux and macOS.

mod background_process;
mod caret_blink;

pub use background_process::hide_console_window;
pub use caret_blink::caret_blink_interval;
