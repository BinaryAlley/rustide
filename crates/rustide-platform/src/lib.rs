//! Operating system calls that differ between Windows, Linux and macOS.

mod background_process;
mod caret_blink;
mod configuration_folder;

pub use background_process::hide_console_window;
pub use caret_blink::caret_blink_interval;
pub use configuration_folder::configuration_folder;
