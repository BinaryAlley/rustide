//! Breakpoints: the margin of the editor with its dots, the marks behind the statements, the commands with their rows, the box Breakpoint Settings, the
//! Breakpoints window, and the states `debug.breakpoints`, `debug.breakpoint-settings` and `breakpoints.window`. Running to a place in the source is here too,
//! which finds the statement in the same way.
//!
//! The breakpoints themselves are kept by [`rustide_user_interface::BreakpointService`], which this crate starts. The behavior is specified in
//! `specs/debugger/breakpoints.md`.

mod box_control;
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
mod condition_row;
mod inserting_breakpoints;
mod label_row;
mod labels_and_groups;
mod labels_list;
mod open_menu;
mod row_argument;
mod run_to_click;
mod run_to_place;
mod settings_box;
mod settings_box_commands;
mod settings_box_input;
mod settings_box_state;
mod settings_box_view;
mod statement_search;
mod window_commands;
mod window_menus;
mod words_dialog;
mod words_form;

pub use breakpoints_registration::register_breakpoints;
