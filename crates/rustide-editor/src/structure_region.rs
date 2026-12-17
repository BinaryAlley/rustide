//! The [`StructureRegion`] type.

use std::ops::RangeInclusive;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::StructureKind;

/// A multi-line construct: a block a user can collapse, whose header line carries the collapse glyph, or a list. A
/// structure guide runs beside its inner lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructureRegion {
    /// The start of the header line, where the construct starts: it shows the collapse glyph, stays visible when
    /// collapsed, and its indentation places the structure guide.
    pub header: ByteOffset,
    /// Where the construct opens: its opening delimiter.
    pub open: ByteOffset,
    /// Where the construct closes: its closing delimiter.
    pub close: ByteOffset,
    /// What the construct is.
    pub kind: StructureKind,
}

impl StructureRegion {
    /// Returns whether a user can collapse the region.
    pub fn is_collapsible(&self) -> bool {
        self.kind == StructureKind::Block
    }

    /// Returns the header line in `snapshot`.
    pub fn header_line(&self, snapshot: &TextSnapshot) -> LineIndex {
        snapshot.line_of(self.header)
    }

    /// Returns the line the construct closes on in `snapshot`.
    pub fn close_line(&self, snapshot: &TextSnapshot) -> LineIndex {
        snapshot.line_of(self.close)
    }

    /// Returns the lines collapsing hides in `snapshot`: those after the header, to the closing line.
    pub fn hidden_lines(&self, snapshot: &TextSnapshot) -> RangeInclusive<LineIndex> {
        LineIndex::new(self.header_line(snapshot).get().saturating_add(1))..=self.close_line(snapshot)
    }

    /// Returns the lines the structure guide passes in `snapshot` (EDITOR-022): from the line after the opening
    /// delimiter's to the line before the closing delimiter's, or through it when the closing delimiter ends a line of
    /// content instead of starting its own. Empty when there are none.
    pub fn guide_lines(&self, snapshot: &TextSnapshot) -> RangeInclusive<LineIndex> {
        let first = snapshot.line_of(self.open).get().saturating_add(1);
        let close_line = self.close_line(snapshot);
        let line_start = snapshot.line_start(close_line).unwrap_or_default();
        let starts_its_line = snapshot.text_in(line_start..self.close).is_ok_and(|before| before.trim().is_empty());
        let last = if starts_its_line { close_line.get().checked_sub(1) } else { Some(close_line.get()) };
        match last {
            Some(last) if last >= first => LineIndex::new(first)..=LineIndex::new(last),
            _ => RangeInclusive::new(LineIndex::new(1), LineIndex::new(0)),
        }
    }

    /// Returns whether the region still spans more than one line and opens and closes with its delimiters in
    /// `snapshot`.
    pub fn is_valid_in(&self, snapshot: &TextSnapshot) -> bool {
        let (open, close) = self.kind.delimiters();
        self.header <= self.open
            && self.open < self.close
            && snapshot.character_after(self.open) == Some(open)
            && snapshot.character_after(self.close) == Some(close)
            && self.header_line(snapshot) < self.close_line(snapshot)
    }
}

#[cfg(test)]
#[path = "../tests/unit/structure_region.rs"]
mod tests;
