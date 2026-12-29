//! The tool window Processes: the programs that are being debugged, with the mark of the current one and a toolbar.
//!
//! The programs come from [`rustide_user_interface::DebugService`], which also has the current one: a double click here chooses it there, and every other
//! window follows. The behavior is specified in `specs/debugger/processes-window.md`.

mod process_column;
mod process_rows;
mod processes_columns;
mod processes_service;
mod processes_toolbar;
mod processes_window;
mod window_commands;

pub use processes_window::{PROCESSES_WINDOW, register_processes_window};
