//! The tool windows Locals and Autos: the variables of the frame that a paused program is in, as a tree with their names, values and types, with a toolbar and
//! a context menu; and the box in the editor with the value of the name under the pointer, which shows one of these variables with its members.
//!
//! Both windows are one kind of window with other rows, so that a further one, such as Watch, is another [`variables_window_kind::VariablesWindowKind`]. The
//! variables come from the debugger through [`rustide_user_interface::DebugService`]. The behavior is specified in `specs/debugger/variables.md`.

mod hexadecimal;
mod member_list;
mod named_variable;
mod node_numbers;
mod pause_variables;
mod pointed_variable;
mod statement_names;
mod value_box;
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
mod window_commands;

pub use variables_window::register_variables_windows;
pub use variables_window_kind::{AUTOS_WINDOW, LOCALS_WINDOW};
