//! The [`RecoveredText`] type.

use std::sync::Arc;

use rustide_editor::PreparedChange;
use rustide_text::{LineEnding, TextEncoding};

/// The text of a copy that a crash has left behind, for the document that it is a copy of ([`crate::DocumentView::recover_text`]).
#[derive(Debug, Clone)]
pub struct RecoveredText {
    /// The text, with its line breaks as they were.
    pub text: Arc<str>,
    /// What makes the document's text into that one, worked out in the background, or `None` when the document had no text because its file could not be read.
    pub change: Option<PreparedChange>,
    /// The encoding that the document was to be saved in.
    pub encoding: TextEncoding,
    /// The kind of line ends that new lines got, or `None` when that is not known.
    pub line_ending: Option<LineEnding>,
}
