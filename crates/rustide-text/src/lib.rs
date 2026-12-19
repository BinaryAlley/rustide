//! Text for the editor: ropes, immutable versioned snapshots, edits, and mapping positions across versions.

mod bias;
mod byte_offset;
mod edit_composition;
mod edited_text;
mod error;
mod line_ending;
mod line_index;
mod reversible_edits;
mod text_buffer;
mod text_change;
mod text_edit;
mod text_encoding;
mod text_position;
mod text_snapshot;
mod text_version;

pub use bias::Bias;
pub use byte_offset::ByteOffset;
pub use edit_composition::compose_edits;
pub use edited_text::EditedText;
pub use error::TextError;
pub use line_ending::LineEnding;
pub use line_index::LineIndex;
pub use reversible_edits::{ReversibleEdits, apply_edits};
pub use text_buffer::TextBuffer;
pub use text_change::TextChange;
pub use text_edit::TextEdit;
pub use text_encoding::{DecodedText, TextEncoding};
pub use text_position::TextPosition;
pub use text_snapshot::TextSnapshot;
pub use text_version::TextVersion;
