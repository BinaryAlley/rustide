//! The [`TextRows`] type.

use std::ops::Range;

/// The most bytes a row has, far more than fit beside each other on a screen. It keeps the work for one row small whatever the text is.
const LONGEST_ROW: usize = 16_384;

/// How many rows before the one with a change are worked out again. A row ends where the next word does not fit, so a change can move the end of the row
/// before it. The character that did not fit can also belong together with the changed one, so one more is taken.
const ROWS_BEFORE_CHANGE: usize = 2;

/// How many rows are worked out at once after a change, or in a frame that checks what changes left. In a long line without spaces each row after a change
/// starts elsewhere than before, and the many rows that cannot be seen do not make the user wait.
const ROWS_AT_ONCE: usize = 500;

/// How far rows were worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkedOut {
    /// To the end of the text.
    End,
    /// To this byte, where a row started before too, so that the rows after it stay the same.
    SameRow(usize),
    /// To this byte, where as many were done as at once.
    Limit(usize),
}

/// Where the rows of a text start, which a text field shows one below the other: one for each line, and more for a line that wraps.
///
/// What the next row starts with depends only on the text from the start of a row on. So after a change only the rows around it are worked out, until a row
/// starts where one did before, and a long text costs no more than a short one. How long a row gets is for `row_length` to say, which each function takes: it
/// gets the rest of a line and returns how many bytes of it the row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextRows {
    /// The byte each row starts at, in order. There is always the first row, at 0.
    starts: Vec<usize>,
    /// The start of the last row before those that are still as they were before a change. They divide the text completely, at places near the right ones.
    unchecked_from: Option<usize>,
}

impl TextRows {
    /// Returns the one row of a text that does not wrap and has no line breaks.
    pub(crate) fn single() -> Self {
        Self { starts: vec![0], unchecked_from: None }
    }

    /// Returns the rows of `text`.
    pub(crate) fn of(text: &str, mut row_length: impl FnMut(&str) -> usize) -> Self {
        let mut rows = Self::single();
        while let Some(start) = next_start(text, rows.last_start(), &mut row_length) {
            rows.starts.push(start);
        }
        rows
    }

    /// Returns whether `text` has at most `count` rows, without working out more than that.
    pub(crate) fn fits(text: &str, count: usize, mut row_length: impl FnMut(&str) -> usize) -> bool {
        let mut start = 0;
        for _ in 0..count {
            match next_start(text, start, &mut row_length) {
                Some(next) => start = next,
                None => return true,
            }
        }
        false
    }

    /// Works out the rows of `text` after `removed` bytes at `start` were replaced by `inserted` bytes. Where the rows do not soon start where they did before,
    /// the ones further on stay as they were until [`Self::check_more`] comes to them.
    pub(crate) fn follow_change(&mut self, text: &str, start: usize, (removed, inserted): (usize, usize), row_length: impl FnMut(&str) -> usize) {
        let first = self.row_of(start).saturating_sub(ROWS_BEFORE_CHANGE);
        let first_start = self.starts.get(first).copied().unwrap_or_default();
        let removed_end = start.saturating_add(removed);
        let moved = |place: usize| place.max(removed_end).saturating_sub(removed).saturating_add(inserted);
        let unchecked = self.unchecked_from.map(|place| if place <= first_start { place } else { moved(place) });
        let later_starts = self.starts.split_off(self.starts.partition_point(|row_start| *row_start < removed_end));
        let later_starts: Vec<usize> = later_starts.into_iter().map(moved).collect();
        // The first row is never worked out again: it starts the text.
        self.starts.truncate(first.saturating_add(1));
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        let worked_out = self.work_out(text, &later_starts, start.saturating_add(inserted), true, row_length);
        self.unchecked_from = match (unchecked, worked_out) {
            (Some(place), _) if place <= first_start => Some(place),
            (_, WorkedOut::Limit(next)) => Some(next),
            (Some(place), WorkedOut::SameRow(next)) => Some(place.max(next)),
            (None, WorkedOut::SameRow(_)) | (_, WorkedOut::End) => None,
        };
    }

    /// Returns whether all the rows are right: no change left any for [`Self::check_more`].
    pub(crate) const fn is_checked(&self) -> bool {
        self.unchecked_from.is_none()
    }

    /// Works out some of the rows of `text` that earlier changes left as they were.
    pub(crate) fn check_more(&mut self, text: &str, row_length: impl FnMut(&str) -> usize) {
        let Some(place) = self.unchecked_from else { return };
        let later_starts = self.starts.split_off(self.row_of(place).saturating_add(1));
        self.unchecked_from = match self.work_out(text, &later_starts, 0, false, row_length) {
            WorkedOut::Limit(next) | WorkedOut::SameRow(next) => Some(next),
            WorkedOut::End => None,
        };
    }

    /// Works out the rows of `text` after the last one there is, of which `later_starts` are where they started before: those up to the byte `changed_end`, and
    /// then as many as are done at once. It stops early at a row that starts where one did before when `stops_at_same_row` is set.
    fn work_out(
        &mut self,
        text: &str,
        later_starts: &[usize],
        changed_end: usize,
        stops_at_same_row: bool,
        mut row_length: impl FnMut(&str) -> usize,
    ) -> WorkedOut {
        let mut later_starts = later_starts;
        let mut count = 0_usize;
        while let Some(next) = next_start(text, self.last_start(), &mut row_length) {
            let passed = later_starts.partition_point(|later| *later < next);
            later_starts = later_starts.get(passed..).unwrap_or_default();
            let is_same_row = later_starts.first() == Some(&next);
            if is_same_row && stops_at_same_row {
                self.starts.extend_from_slice(later_starts);
                return WorkedOut::SameRow(next);
            }
            self.starts.push(next);
            count = count.saturating_add(usize::from(next >= changed_end));
            if count == ROWS_AT_ONCE {
                self.starts.extend_from_slice(later_starts.get(usize::from(is_same_row)..).unwrap_or_default());
                return WorkedOut::Limit(next);
            }
        }
        WorkedOut::End
    }

    /// Returns how many rows there are.
    pub(crate) const fn count(&self) -> usize {
        self.starts.len()
    }

    /// Returns the last row that starts at or before the byte `offset`.
    pub(crate) fn row_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset).saturating_sub(1)
    }

    /// Returns the bytes of `text` in the row `row`, without the line break after them; the end of the text for a row that does not exist.
    pub(crate) fn range(&self, row: usize, text: &str) -> Range<usize> {
        let start = self.starts.get(row).copied().unwrap_or(text.len());
        let end = self.starts.get(row.saturating_add(1)).copied().unwrap_or(text.len());
        // Only the end of a row can be a line break.
        let has_break = text.get(start..end).is_some_and(|row_text| row_text.ends_with('\n'));
        start..if has_break { end.saturating_sub(1) } else { end }
    }

    /// Returns whether the line of the row `row` goes on in the next row, so that the place between them is in both.
    pub(crate) fn goes_on(&self, row: usize, text: &str) -> bool {
        self.starts.get(row.saturating_add(1)) == Some(&self.range(row, text).end)
    }

    /// Returns where the last row starts.
    fn last_start(&self) -> usize {
        self.starts.last().copied().unwrap_or_default()
    }
}

/// Returns where the row after the one at the byte `start` of `text` starts, or `None` when that is the last one.
fn next_start(text: &str, start: usize, row_length: &mut impl FnMut(&str) -> usize) -> Option<usize> {
    let ahead = text.get(start..text.floor_char_boundary(start.saturating_add(LONGEST_ROW)))?;
    let line = ahead.split('\n').next().unwrap_or_default();
    let first_character = line.chars().next().map_or(0, char::len_utf8);
    let length = if line.is_empty() { 0 } else { row_length(line).clamp(first_character, line.len()) };
    let end = start.saturating_add(length);
    let has_break = length == line.len() && line.len() < ahead.len();
    (end < text.len()).then(|| if has_break { end.saturating_add(1) } else { end })
}

#[cfg(test)]
#[path = "../tests/unit/text_rows.rs"]
mod tests;
