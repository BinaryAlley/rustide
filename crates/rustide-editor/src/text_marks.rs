//! The [`TextMarks`] type.

use std::{ops::Range, sync::Arc};

use rustide_text::{Bias, ByteOffset, TextVersion};

use crate::EditorError;

/// How many marks that are gone [`TextMarks::first_from`] looks at one by one, before it begins to pass over the ones behind them.
const PATIENCE: u32 = 8;

/// Ranges of a text that a feature wants to be seen, such as the matches of a search.
///
/// They belong to one version of the text and are never changed. Whoever shows the text asks for those in view, and each is mapped to the text as it is now
/// when it is asked for (AGENTS.md rule 25), so an edit costs nothing here, also with 1,000,000 ranges, and neither does handing them on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMarks {
    /// The ranges, in order and none over another.
    ranges: Arc<[Range<ByteOffset>]>,
    /// The indexes of the empty ranges.
    empty: Arc<[usize]>,
    /// The version of the text that the ranges belong to.
    version: TextVersion,
    /// The index of the one that another kind of marks shows in the text.
    left_out: Option<usize>,
}

impl TextMarks {
    /// Creates marks for `ranges` of the text at `version`. They are in the order of the text and do not overlap; an empty one marks a place. This looks at
    /// each of them, so do it off the user interface thread when they can be many.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::MarksOutOfOrder`] when they overlap or are out of order, or one ends before it begins.
    pub fn new(ranges: Arc<[Range<ByteOffset>]>, version: TextVersion) -> Result<Self, EditorError> {
        let mut previous_end = ByteOffset::default();
        let mut empty = Vec::new();
        for (index, range) in ranges.iter().enumerate() {
            if range.start < previous_end || range.end < range.start {
                return Err(EditorError::MarksOutOfOrder { offset: range.start });
            }
            if range.is_empty() {
                empty.push(index);
            }
            previous_end = range.end;
        }
        Ok(Self { ranges, empty: Arc::from(empty), version, left_out: None })
    }

    /// Returns the same marks, of which the one with the index `left_out` is not drawn in the text ([`Self::touching`]), because it is shown there by a mark of
    /// another kind, such as the match that is selected. In a scroll bar it counts as before.
    #[must_use]
    pub fn leaving_out(&self, left_out: Option<usize>) -> Self {
        Self { left_out, ..self.clone() }
    }

    /// Returns the version of the text that the ranges belong to.
    pub const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns how many there are.
    pub fn count(&self) -> usize {
        self.ranges.len()
    }

    /// Returns the marks that touch `range` of the text as it is now, in order and where they are now. `map` says where an offset of the marks' version is now,
    /// as [`crate::EditorModel::map_offset`] does; it is not the model itself, because the Output window has none. Text put in at an edge of a mark is outside
    /// it, text put in inside belongs to it, and a mark whose whole text was deleted or replaced is gone. A mark that was empty from the beginning moves as one
    /// place: it stays before text that is put in right there, and where text around it is deleted it stays at that place, so it is never gone. Several that
    /// have come to the same place are given once. The one that is left out ([`Self::leaving_out`]) is not among them.
    ///
    /// The time this takes grows with the number of marks in `range`, and with the logarithm of the number of all marks times the number of edits since
    /// [`Self::version`].
    pub fn touching(&self, range: Range<ByteOffset>, map: impl Fn(ByteOffset, Bias) -> ByteOffset) -> Vec<Range<ByteOffset>> {
        let mut found = Vec::new();
        let mut index = self.index_reaching(range.start, &map);
        // The end of the part is compared with where a mark would begin if nothing was put in right before it, because only these places are in order.
        while self.ranges.get(index).is_some_and(|mark| map(mark.start, Bias::Left) <= range.end) {
            let (place, next) = self.place_at(index, &map);
            found.extend(place.filter(|place| place.start <= range.end && self.left_out != Some(index)));
            index = next;
        }
        found
    }

    /// Returns the first mark that begins at or after `offset` of the text as it is now, where it is now; `map` is as for [`Self::touching`]. Whoever needs few
    /// of very many marks, such as a scroll bar, goes from one to the next place it is interested in with this.
    ///
    /// The time it takes grows with the logarithm of the number of marks only. So when an edit has deleted or replaced very many marks one by one, some that
    /// are left between these can be passed over.
    pub fn first_from(&self, offset: ByteOffset, map: impl Fn(ByteOffset, Bias) -> ByteOffset) -> Option<Range<ByteOffset>> {
        let mut index = self.index_reaching(offset, &map);
        let mut gone_count = 0_u32;
        while index < self.ranges.len() {
            let (place, next) = self.place_at(index, &map);
            if place.as_ref().is_some_and(|found| found.start >= offset) {
                return place;
            }
            index = next;
            if place.is_none() {
                gone_count = gone_count.saturating_add(1);
                let passed_over = gone_count.checked_sub(PATIENCE).map_or(0, |further| 1_usize.checked_shl(further).unwrap_or(usize::MAX));
                index = index.saturating_add(passed_over);
            }
        }
        None
    }

    /// Returns the index of the first mark that ends at or after `offset` of the text as it is now.
    fn index_reaching(&self, offset: ByteOffset, map: &impl Fn(ByteOffset, Bias) -> ByteOffset) -> usize {
        self.ranges.partition_point(|mark| map(mark.end, Bias::Left) < offset)
    }

    /// Returns where the mark at `index` is now, or `None` when it is gone, and the index to go on with. Where a deletion has brought many marks to one place,
    /// it stands for all of them: they are passed at once, and the place is given when one of them was empty from the beginning.
    fn place_at(&self, index: usize, map: &impl Fn(ByteOffset, Bias) -> ByteOffset) -> (Option<Range<ByteOffset>>, usize) {
        let Some(mark) = self.ranges.get(index) else { return (None, index) };
        let following = index.saturating_add(1);
        let end = map(mark.end, Bias::Left);
        if !mark.is_empty() {
            let start = map(mark.start, Bias::Right);
            if start < end {
                return (Some(start..end), following);
            }
        }
        let is_here = |other: &Range<ByteOffset>| map(other.end, Bias::Left) <= end;
        let next = match self.ranges.get(following) {
            Some(other) if is_here(other) => following.saturating_add(self.ranges.get(following..).map_or(0, |rest| rest.partition_point(is_here))),
            Some(_) | None => following,
        };
        let first_empty = self.empty.get(self.empty.partition_point(|empty| *empty < index));
        (first_empty.filter(|empty| **empty < next).map(|_| end..end), next)
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_marks.rs"]
mod tests;
