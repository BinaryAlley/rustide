//! The tool windows Locals and Autos: the variables of the frame that a paused program is in, as a tree with their names, values and types, with a toolbar and
//! a context menu; and the box in the editor with the value of the name under the pointer, which shows one of these variables with its members.
//!
//! Watch 1 to Watch 4 list expressions instead, which [`rustide_user_interface::ExpressionService`] evaluates and the open solution keeps. The dialog Quick
//! Watch has one more such list, for a single expression.
//!
//! All of them are one kind of window with other rows, a [`variables_window_kind::VariablesWindowKind`] each. The variables come from the debugger through
//! [`rustide_user_interface::DebugService`]. The behavior is specified in `specs/debugger/variables.md`.

mod editor_watch;
mod expression_box;
mod hexadecimal;
mod member_list;
mod named_variable;
mod node_numbers;
mod pause_variables;
mod pointed_variable;
mod quick_watch;
mod quick_watch_commands;
mod quick_watch_dialog;
mod row_box;
mod statement_names;
mod value_box;
mod value_editing;
mod variable_column;
mod variable_row;
mod variable_rows;
mod variables_columns;
mod variables_list;
mod variables_service;
mod variables_toolbar;
mod variables_view;
mod variables_window;
mod variables_window_kind;
mod watch;
mod watch_changes;
mod watch_commands;
mod watch_holder;
mod watch_lists;
mod watch_memory;
mod watch_number;
mod watching;
mod window_commands;

pub use variables_window::register_variables_windows;
pub use variables_window_kind::{AUTOS_WINDOW, LOCALS_WINDOW};
