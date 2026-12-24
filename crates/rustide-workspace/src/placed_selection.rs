//! The [`PlacedSelection`] type.

use rustide_text::TextPosition;

/// A selection in a document as lines and columns, which still say something when the text has changed since. An empty one is a caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedSelection {
    /// Where the selection starts from.
    pub anchor: TextPosition,
    /// Where it leads to, which is where its caret is.
    pub head: TextPosition,
}
