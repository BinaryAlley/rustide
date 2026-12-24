//! Breakpoints in the editor: the margin with its dots, the marks behind the statements, the commands with their rows and the state `debug.breakpoints`.
//!
//! The breakpoints themselves are kept by [`rustide_user_interface::BreakpointService`], which this crate starts. The behavior is specified in
//! `specs/debugger/breakpoints.md`.

mod breakpoint_bar;
mod breakpoint_commands;
mod breakpoint_margin;
mod breakpoint_marks;
mod breakpoint_places;
mod breakpoint_settings;
mod breakpoint_target;
mod breakpoints_registration;
mod breakpoints_state;
mod changing_all;
mod statement_search;

pub use breakpoints_registration::register_breakpoints;
