//! The editor model, with no drawing: carets and selections, caret movement, editing, undo, outlining structure and
//! folding, and the completion list's filtering and selection.

mod brace_structure_provider;
mod caret_navigation;
mod classification_map;
mod completion_history;
mod completion_matching;
mod completion_session;
mod copied_text;
mod display_map;
mod display_row;
mod editor_model;
mod editor_settings;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod movement;
mod outlining;
mod save_point;
mod selection;
mod selection_mode;
mod selections;
mod structure_kind;
mod structure_provider;
mod structure_region;
mod text_search;
mod undo_history;
mod zoom_level;

pub use brace_structure_provider::BraceStructureProvider;
pub use caret_navigation::{offset_at_visual_column, visual_column};
pub use classification_map::ClassificationMap;
pub use completion_history::CompletionHistory;
pub use completion_session::{
    COMPLETION_PAGE_ROWS, CompletionKey, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession, KeyDecision, KindButton, ShownItem,
};
pub use copied_text::CopiedText;
pub use display_map::DisplayMap;
pub use display_row::DisplayRow;
pub use editor_model::{CommentAction, EditorModel, LetterCase};
pub use editor_settings::{EditorSettings, Indentation};
pub use error::EditorError;
pub use movement::Movement;
pub use outlining::Outlining;
pub use save_point::SavePoint;
pub use selection::Selection;
pub use selection_mode::SelectionMode;
pub use selections::{Selections, VirtualSpace};
pub use structure_kind::StructureKind;
pub use structure_provider::StructureProvider;
pub use structure_region::StructureRegion;
pub use zoom_level::ZoomLevel;
