//! The Exception Settings tool window: a tree of exception types with check boxes, which say at which of them the debugger pauses the program where they are
//! thrown, with its toolbar, its search box and its context menu.
//!
//! What the user chooses is kept in the settings and told to the debugger through [`rustide_user_interface::DebugService`]. The behavior is specified in
//! `specs/debugger/running-and-stepping.md`, DEBUGRUN-064 to DEBUGRUN-069.

mod exception_choices;
mod exception_column;
mod exception_group;
mod exception_rows;
mod exception_settings_columns;
mod exception_settings_service;
mod exception_settings_toolbar;
mod exception_settings_window;
mod exception_target;
mod listed_group;
mod runtime_exceptions;
mod type_name;
mod type_name_error;
mod window_commands;

pub use exception_settings_window::{EXCEPTION_SETTINGS_WINDOW, register_exception_settings_window};
