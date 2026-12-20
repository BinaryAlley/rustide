//! The editor model, with no drawing: carets and selections, caret movement, editing, undo, outlining structure and
//! folding, indentation, the automatic closing of brackets and quotes, and the completion list's filtering and
//! selection.

mod brace_indentation_provider;
mod brace_structure_provider;
mod bracket_pair;
mod caret_navigation;
mod classification_map;
mod classification_to_update;
mod completion_history;
mod completion_matching;
mod completion_session;
mod copied_text;
mod declared_name;
mod display_map;
mod display_row;
mod editor_model;
mod editor_settings;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod indentation_provider;
mod line_blocks;
mod line_measuring;
mod line_widths;
mod movement;
mod opening_brace_style;
mod outlining;
mod region_index;
mod save_point;
mod selection;
mod selection_mode;
mod selections;
mod shown_character;
mod step_id;
mod structure_kind;
mod structure_provider;
mod structure_region;
mod text_at_hand;
mod text_block;
mod text_followers;
mod text_marks;
mod text_search;
mod text_to_change;
mod undo_history;
mod visual_columns;
mod widest_line;
mod word_lengths;
mod zoom_level;

pub use brace_indentation_provider::BraceIndentationProvider;
pub use brace_structure_provider::BraceStructureProvider;
pub use bracket_pair::BracketPair;
pub use caret_navigation::{offset_at_visual_column, visual_column};
pub use classification_map::ClassificationMap;
pub use classification_to_update::{ClassificationToUpdate, UpdatedClassification};
pub use completion_history::CompletionHistory;
pub use completion_session::{
    COMPLETION_PAGE_ROWS, CompletionKey, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession, KeyDecision, KindButton, ShownItem,
};
pub use copied_text::CopiedText;
pub use declared_name::DeclaredName;
pub use display_map::DisplayMap;
pub use display_row::DisplayRow;
pub use editor_model::{CommentAction, DiscardedSteps, EditorModel, LetterCase};
pub use editor_settings::{EditorSettings, Indentation};
pub use error::EditorError;
pub use indentation_provider::IndentationProvider;
pub use line_measuring::LineMeasuring;
pub use line_widths::LineWidths;
pub use movement::Movement;
pub use opening_brace_style::OpeningBraceStyle;
pub use outlining::Outlining;
pub use region_index::RegionIndex;
pub use save_point::SavePoint;
pub use selection::Selection;
pub use selection_mode::SelectionMode;
pub use selections::{Selections, VirtualSpace};
pub use shown_character::ShownCharacter;
pub use step_id::StepId;
pub use structure_kind::StructureKind;
pub use structure_provider::StructureProvider;
pub use structure_region::StructureRegion;
pub use text_at_hand::{place_at_hand, text_at_hand};
pub use text_block::TextBlock;
pub use text_marks::TextMarks;
pub use text_to_change::{PreparedChange, TextToChange};
pub use visual_columns::{next_column, offset_at_column, shown_characters, text_columns};
pub use word_lengths::{word_length_after, word_length_before, word_lengths_around};
pub use zoom_level::ZoomLevel;
