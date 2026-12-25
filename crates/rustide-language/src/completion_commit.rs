//! The [`CompletionCommit`] type.

use rustide_text::{ByteOffset, TextEdit, TextVersion};

/// The edits that commit an item whose insertion is complex (COMPLETION-023, COMPLETION-068).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionCommit {
    /// The version of the text the edits apply to, which is the one that the item's list was asked for (COMPLETION-183).
    pub version: TextVersion,
    /// The edits, in order and not overlapping, in that version's offsets; they are applied as one undo step.
    pub edits: Vec<TextEdit>,
    /// Where the caret goes after the edits, in the edited text; `None` puts it after the last edit's text.
    pub caret: Option<ByteOffset>,
}
