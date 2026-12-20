//! The [`TextFromDisk`] type.

use std::sync::Arc;

use rustide_editor::PreparedChange;
use rustide_text::{LineEnding, LineIndex, TextEncoding};

/// The text that the file of an open document has on the disk, worked out in the background as a change of the document's text
/// ([`crate::DocumentView::take_from_disk`]).
#[derive(Debug, Clone)]
pub struct TextFromDisk {
    /// What makes the document's text into that of the disk. It is empty when both are equal.
    pub change: PreparedChange,
    /// The encoding of the file.
    pub encoding: TextEncoding,
    /// The line ending of the file, or `None` when it has only one line.
    pub line_ending: Option<LineEnding>,
    /// For each line of the document's text the line that it is in the new one, or `None` when it is not there any more.
    pub kept_lines: Arc<[Option<LineIndex>]>,
}

impl TextFromDisk {
    /// Returns which line of the new text `line` of the document's text is, or `None` when it is not there any more.
    pub fn line_now(&self, line: LineIndex) -> Option<LineIndex> {
        self.kept_lines.get(line.get()).copied().flatten()
    }
}
