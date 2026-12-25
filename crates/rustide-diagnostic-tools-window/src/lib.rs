//! The Diagnostic Tools window: the memory, the garbage collections and the use of the processor of a debugged program on one time line, with the pauses, the
//! exceptions and the output of the session.
//!
//! The window does not measure anything. [`register_diagnostic_tools_window`] returns [`DiagnosticTools`], and whoever measures tells it what happens. The
//! behavior is specified in `specs/debugger/diagnostic-tools.md`.

mod collection_marks;
mod collection_states;
mod diagnostic_tool;
mod diagnostic_tools;
mod diagnostic_tools_window;
mod event_column;
mod event_list;
mod event_log;
mod event_rows;
mod graph_kind;
mod graph_pointer;
mod height_split;
mod numbers;
mod open_menu;
mod pause;
mod ruler_scale;
mod run_stretches;
mod session_event;
mod session_time;
mod summary;
mod time_area;
mod time_painter;
mod time_press;
mod time_span;
mod time_text;
mod time_view;
mod tools_toolbars;
mod value_series;
mod window_commands;

pub use diagnostic_tool::DiagnosticTool;
pub use diagnostic_tools::DiagnosticTools;
pub use diagnostic_tools_window::{DIAGNOSTIC_TOOLS_WINDOW, register_diagnostic_tools_window};
pub use pause::{EventPlace, Pause, PauseKind, Resumption};
