//! The [`RowRooms`] type.

use std::sync::Arc;

use rustide_text::LineIndex;

/// Room above some lines of a text for what is no text of it, such as the lines that a side of a merge does not have (MERGEEDITOR-026). Unlike a
/// [`crate::RowGap`], of which there is one, a text has as many rooms as it needs. Like a gap they are no rows: they only move the rows below them down.
///
/// Finding the rooms above a line takes a time logarithmic in their number. The feature that puts them there gives all of them anew when one changes, and an
/// edit moves those below it along until then.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowRooms {
    /// The rooms, from the top to the bottom, with no line twice.
    rooms: Arc<[RowRoom]>,
}

/// The room above a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowRoom {
    /// The number of the line, which is that behind the last one for room at the end of the text.
    line: usize,
    /// How high this room and all above it are together, in heights of a row.
    rows_through: usize,
}

impl RowRooms {
    /// Creates the rooms from the line that each stands above, in the order of the lines, and how high it is, in heights of a row. The line behind the last one
    /// stands for the end of the text. Rooms above the same line are one, and one without height is none.
    pub fn new(rooms: impl IntoIterator<Item = (LineIndex, usize)>) -> Self {
        let mut found: Vec<RowRoom> = Vec::new();
        let mut total = 0_usize;
        for (line, rows) in rooms.into_iter().filter(|(_, rows)| *rows > 0) {
            total = total.saturating_add(rows);
            match found.last_mut().filter(|last| last.line >= line.get()) {
                Some(last) => last.rows_through = total,
                None => found.push(RowRoom { line: line.get(), rows_through: total }),
            }
        }
        Self { rooms: found.into() }
    }

    /// Returns whether there is no room.
    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }

    /// Returns how high all rooms above the text of `line` are together, in heights of a row.
    pub fn rows_above(&self, line: LineIndex) -> usize {
        let through = self.rooms.partition_point(|room| room.line <= line.get());
        through.checked_sub(1).and_then(|last| self.rooms.get(last)).map_or(0, |room| room.rows_through)
    }

    /// Returns these rooms after an edit that began in `first_edited` and made `old_count` lines `new_count`: those below that line stay above their lines.
    pub(crate) fn moved(&self, first_edited: LineIndex, old_count: usize, new_count: usize) -> Self {
        if self.is_empty() || old_count == new_count {
            return self.clone();
        }
        let first = first_edited.get();
        let mut above = 0_usize;
        let moved = self.rooms.iter().map(|room| {
            let rows = room.rows_through.saturating_sub(above);
            above = room.rows_through;
            let line = if room.line > first { room.line.saturating_add(new_count).saturating_sub(old_count).max(first) } else { room.line };
            (LineIndex::new(line), rows)
        });
        Self::new(moved)
    }
}

#[cfg(test)]
#[path = "../tests/unit/row_rooms.rs"]
mod tests;
