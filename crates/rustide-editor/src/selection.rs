//! The [`Selection`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// The selected text, from where the selection started (the anchor) to where the caret is (the head). An empty
/// selection is just the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Selection {
    /// Where the selection started; it stays put while the selection is extended.
    pub anchor: ByteOffset,
    /// Where the caret is.
    pub head: ByteOffset,
}

impl Selection {
    /// Creates a selection from `anchor` to `head`.
    pub const fn new(anchor: ByteOffset, head: ByteOffset) -> Self {
        Self { anchor, head }
    }

    /// Creates an empty selection: the caret at `offset`.
    pub const fn caret(offset: ByteOffset) -> Self {
        Self { anchor: offset, head: offset }
    }

    /// Returns whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Returns the selected range, in text order.
    pub fn range(&self) -> Range<ByteOffset> {
        self.start()..self.end()
    }

    /// Returns where the selection starts in the text.
    pub fn start(&self) -> ByteOffset {
        self.anchor.min(self.head)
    }

    /// Returns where the selection ends in the text.
    pub fn end(&self) -> ByteOffset {
        self.anchor.max(self.head)
    }
}

#[cfg(test)]
#[path = "../tests/unit/selection.rs"]
mod tests;
