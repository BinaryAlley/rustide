//! Operating system calls that differ between Windows, Linux and macOS.

mod background_process;

pub use background_process::hide_console_window;
