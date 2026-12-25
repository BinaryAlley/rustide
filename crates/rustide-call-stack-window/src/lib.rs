//! The tool window Call Stack: the frames of the thread in which a debugged program has paused, the newest at the top, with a toolbar.
//!
//! The frames come from [`rustide_user_interface::DebugService`], which also has the current frame: a double click here chooses it there, and every other
//! window follows. The dots come from [`rustide_user_interface::BreakpointService`]. The behavior is specified in `specs/debugger/running-and-stepping.md`.

mod call;
mod call_breakpoints;
mod call_column;
mod call_mark;
mod call_rows;
mod call_stack;
mod call_stack_columns;
mod call_stack_service;
mod call_stack_toolbar;
mod call_stack_window;
mod window_commands;

pub use call_stack_window::{CALL_STACK_WINDOW, register_call_stack_window};
