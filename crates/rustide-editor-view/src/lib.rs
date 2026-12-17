//! The editor view drawn with gpui, and the text document editor that opens files in it.

mod editor_commands;
mod editor_font;
mod editor_frame;
mod editor_geometry;
mod editor_input;
mod editor_painter;
mod editor_pointer;
mod editor_render;
mod editor_view;
mod structure_providers;
mod text_editor;

pub use editor_view::EditorView;
pub use structure_providers::register_structure_provider;
pub use text_editor::{TEXT_EDITOR, register_text_editor};
