//! The [`TextStep`] type.

use gpui::SharedString;
use rustide_text::{TextEdit, TextVersion};

/// A change of an open document's text that a feature makes as one step of the document's history ([`crate::DocumentEntry::change_text`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextStep {
    /// What the step is called in the lists of steps (UNDOREDO-030).
    pub name: SharedString,
    /// The version of the text for which the edits were worked out. When the text has another one by now, nothing is changed.
    pub version: TextVersion,
    /// The edits, in the text at that version. They are in order and do not overlap. They can come from another thread.
    pub edits: Vec<TextEdit>,
}
