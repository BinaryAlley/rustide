//! The [`LineSelection`] type: what is selected of a text that is drawn line by line.

use std::ops::Range;

/// A place in a text that is drawn line by line: the line, counted from 0, and the byte in it.
pub type LinePlace = (usize, usize);

/// What is selected of a text that is drawn line by line, from where the mouse was pressed to where it is. The owner of the text knows what a line is: a
/// row of a comparison, or a piece of a line that is drawn on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSelection {
    /// Where the mouse was pressed.
    pub anchor: LinePlace,
    /// Where it is, or was released.
    pub head: LinePlace,
}

impl LineSelection {
    /// Returns which bytes of `line` are selected, which is `length` bytes long, and whether the selection goes on after it, or `None` when nothing of it is.
    pub fn range_in(&self, line: usize, length: usize) -> Option<(Range<usize>, bool)> {
        let (start, end) = (self.anchor.min(self.head), self.anchor.max(self.head));
        if start == end || line < start.0 || line > end.0 {
            return None;
        }
        let from = if line == start.0 { start.1.min(length) } else { 0 };
        let to = if line == end.0 { end.1.min(length) } else { length };
        Some((from..to, line < end.0))
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_selection.rs"]
mod tests;
