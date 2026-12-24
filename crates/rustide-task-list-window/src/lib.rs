//! The Task List tool window: the comments of the solution that begin with a token such as TODO, as a list with columns, with its toolbar and context menu.
//!
//! The comments are found in the frontend, from what each language says about its files ([`rustide_editor::StructureProvider::comment_lines`]), on a
//! background thread. The behavior is specified in `specs/task-list/task-list.md`.

mod task_column;
mod task_file;
mod task_grouping;
mod task_list;
mod task_list_columns;
mod task_list_service;
mod task_list_toolbar;
mod task_list_window;
mod task_rows;
mod task_scan;
mod task_token;
mod task_view;
mod token_finder;
mod window_commands;

pub use task_list_window::{TASK_LIST_WINDOW, register_task_list_window};
