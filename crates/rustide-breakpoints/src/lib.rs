//! Breakpoints: the margin of the editor with its dots, the marks behind the statements, the commands with their rows, the Breakpoints window, and the states
//! `debug.breakpoints` and `breakpoints.window`.
//!
//! The breakpoints themselves are kept by [`rustide_user_interface::BreakpointService`], which this crate starts. The behavior is specified in
//! `specs/debugger/breakpoints.md`.

mod breakpoint_bar;
mod breakpoint_column;
mod breakpoint_commands;
mod breakpoint_exchange;
mod breakpoint_glyph;
mod breakpoint_margin;
mod breakpoint_marks;
mod breakpoint_places;
mod breakpoint_rows;
mod breakpoint_settings;
mod breakpoint_target;
mod breakpoints_columns;
mod breakpoints_registration;
mod breakpoints_state;
mod breakpoints_toolbar;
mod breakpoints_view;
mod breakpoints_window;
mod changing_all;
mod changing_shown;
mod condition_commands;
mod labels_and_groups;
mod open_menu;
mod row_argument;
mod statement_search;
mod window_commands;
mod window_menus;
mod words_dialog;
mod words_form;

pub use breakpoints_registration::register_breakpoints;
