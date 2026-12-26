//! The Output tool window: what running tools say, as text that is colored by the kind of its lines, with its toolbar and context menu.

mod line_color;
mod output_pointer;
mod output_scroll_bar;
mod output_surface;
mod output_text_area;
mod output_toolbar;
mod output_window;
mod searchable_text;
mod window_commands;

pub use line_color::{COLORS_LINES, line_color};
pub use output_window::{OUTPUT_WINDOW, OutputWindow};
