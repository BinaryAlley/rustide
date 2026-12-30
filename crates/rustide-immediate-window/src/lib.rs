//! The Immediate window: a sheet of text whose last line is run in the paused program, with the answers below each other, a history of what a person has run,
//! a context menu, and the completion list of the editor for the last line.
//!
//! The answers come from the debugger through [`rustide_user_interface::DebugService`]. The behavior is specified in `specs/debugger/immediate.md`.

mod immediate_service;
mod immediate_window;
mod input_history;
mod input_text;
mod line_kind;
mod new_lines;
mod sheet;
mod sheet_completion;
mod sheet_pointer;
mod sheet_scroll_bar;
mod sheet_text_area;
mod window_commands;

pub use immediate_window::{IMMEDIATE_WINDOW, register_immediate_window};
