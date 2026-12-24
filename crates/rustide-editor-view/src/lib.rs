//! The editor view drawn with gpui, and the text document editor that opens files in it.
//!
//! A feature shows an editor between the lines of another one through the editor decoration [`EmbeddedEditor`], whose documentation is the contract of
//! that extension point.

mod caret_position;
mod change_tracking;
mod classified_ranges;
mod completion_commands;
mod completion_description;
mod completion_list_view;
mod completion_popup;
mod completion_settings;
mod csharp_options;
mod description_text;
mod editor_changes;
mod editor_commands;
mod editor_context_menu;
mod editor_frame;
mod editor_geometry;
mod editor_input;
mod editor_marks;
mod editor_navigation;
mod editor_options;
mod editor_painter;
mod editor_pointer;
mod editor_render;
mod editor_surface;
mod editor_undo;
mod editor_view;
mod embedded_editor;
mod failed_requests;
mod focused_commands;
mod go_to_line;
mod go_to_line_dialog;
mod grouped_results;
mod horizontal_scroll_bar;
mod inheritance_margin;
mod inheritance_menu;
mod kept_view;
mod language_support;
mod navigation_bar;
mod peek_definition;
mod reference_counting;
mod reference_hints;
mod scrolled_rows;
mod selected_text;
mod shared_language_document;
mod split_drag;
mod split_editor;
mod split_render;
mod structure_providers;
mod symbol_highlights;
mod symbol_information;
mod symbol_information_box;
mod symbol_navigation;
mod symbol_results;
mod symbol_results_columns;
mod symbol_results_rows;
mod symbol_results_window;
mod text_editor;
mod unnecessary_code;

pub use editor_view::EditorView;
pub use embedded_editor::{EmbeddedEditor, EmbeddedStrip, EmbeddedStripContent};
pub use language_support::{LanguageSupport, new_file_contents_for, register_language};
pub use structure_providers::StructureProviders;
pub use symbol_results_window::register_symbol_results_window;
pub use text_editor::{TEXT_EDITOR, register_text_editor};
