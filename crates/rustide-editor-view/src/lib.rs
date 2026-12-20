//! The editor view drawn with gpui, and the text document editor that opens files in it.

mod caret_position;
mod classified_ranges;
mod completion_commands;
mod completion_list_view;
mod completion_popup;
mod completion_settings;
mod csharp_options;
mod description_text;
mod editor_changes;
mod editor_commands;
mod editor_frame;
mod editor_geometry;
mod editor_input;
mod editor_marks;
mod editor_navigation;
mod editor_painter;
mod editor_pointer;
mod editor_render;
mod editor_surface;
mod editor_undo;
mod editor_view;
mod failed_requests;
mod focused_commands;
mod horizontal_scroll_bar;
mod language_support;
mod reference_counting;
mod reference_hints;
mod scrolled_rows;
mod selected_text;
mod symbol_highlights;
mod symbol_information;
mod symbol_information_box;
mod text_editor;

pub use editor_view::EditorView;
pub use language_support::{LanguageSupport, new_file_contents_for, register_language};
pub use text_editor::{TEXT_EDITOR, register_text_editor};
