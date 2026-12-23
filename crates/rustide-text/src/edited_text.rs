//! The [`EditedText`] type.

use std::{mem, ops::Range, sync::Arc};

use ropey::{Rope, RopeBuilder};

use crate::{Bias, ByteOffset, TextEdit, TextError, TextSnapshot, TextVersion};

/// From how many edits on a text is put together anew. Fewer are made one by one, which leaves most of the text shared with the one before.
const MANY_EDITS: usize = 1_000;

/// What edits make of a text, worked out but in no buffer yet, with the way back.
///
/// Working it out takes time in proportion to the number of edits, so for many of them it belongs on a background thread. [`crate::TextBuffer::put`] then takes
/// it over at once, however many edits there are.
#[derive(Debug, Clone)]
pub struct EditedText {
    /// The text before the edits.
    before: TextSnapshot,
    /// The text after them, one version later.
    after: TextSnapshot,
    /// The changes, in the text before them.
    changes: TextChanges,
    /// The changes that take these back, in the text after them.
    reverse: TextChanges,
}

impl EditedText {
    /// Works out what `edits` make of `before`. Their ranges refer to `before` and are in order, without overlapping.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order.
    pub fn new(before: &TextSnapshot, edits: &[TextEdit]) -> Result<Self, TextError> {
        let mut previous_end = ByteOffset::default();
        for edit in edits {
            before.check_range(&edit.range)?;
            if edit.range.start < previous_end {
                return Err(TextError::OverlappingEdits { offset: edit.range.start });
            }
            previous_end = edit.range.end;
        }
        let rope = if edits.len() < MANY_EDITS { rope_after_few(before, edits) } else { rope_after_many(before, edits) }?;
        let (changes, reverse) = TextChanges::of_edits(edits);
        Ok(Self { before: before.clone(), after: TextSnapshot::from_rope(rope, before.version().next()), changes, reverse })
    }

    /// Returns the text before the edits.
    pub const fn before(&self) -> &TextSnapshot {
        &self.before
    }

    /// Returns the text after the edits.
    pub const fn after(&self) -> &TextSnapshot {
        &self.after
    }

    /// Returns the way back, as a change of the text after the edits when that has the version `version`.
    #[must_use]
    pub fn reversed(mut self, version: TextVersion) -> Self {
        mem::swap(&mut self.before, &mut self.after);
        mem::swap(&mut self.changes, &mut self.reverse);
        self.before = TextSnapshot::from_rope(self.before.rope().clone(), version);
        self.after = TextSnapshot::from_rope(self.after.rope().clone(), version.next());
        self
    }

    /// Returns the ranges that the edits left in the text after them, in order. Each has at least one byte: what was only deleted leaves the place it was at.
    pub fn new_ranges(&self) -> impl Iterator<Item = Range<ByteOffset>> {
        self.changes.0.iter().map(|change| ByteOffset::new(change.new_start)..ByteOffset::new(change.end_to_touch()))
    }

    /// Returns whether an edit has put text into `range` of the text after the edits, or has taken text away there. It takes time in proportion to the
    /// logarithm of their number.
    pub fn touches(&self, range: &Range<ByteOffset>) -> bool {
        self.changes.touches(range.start.get(), range.end.get())
    }

    /// Returns the changes, in the text before them.
    pub(crate) const fn changes(&self) -> &TextChanges {
        &self.changes
    }
}

/// The places where one version of a text differs from the one before, in order. Copies share them.
#[derive(Debug, Clone)]
pub(crate) struct TextChanges(Arc<[Change]>);

impl TextChanges {
    /// Returns the changes that `edits` make, which are in order, and those that take them back.
    fn of_edits(edits: &[TextEdit]) -> (Self, Self) {
        let mut growth = 0_isize;
        let changes: Arc<[Change]> = edits
            .iter()
            .map(|edit| {
                let start = edit.range.start.get();
                let removed = edit.range.end.get().saturating_sub(start);
                let change = Change { start, removed, inserted: edit.text.len(), new_start: start.saturating_add_signed(growth) };
                growth = growth.saturating_add(to_signed(edit.text.len())).saturating_sub(to_signed(removed));
                change
            })
            .collect();
        let reverse = changes.iter().map(Change::reversed).collect();
        (Self(changes), Self(reverse))
    }

    /// Returns every change, in order.
    pub(crate) fn all(&self) -> &[Change] {
        &self.0
    }

    /// Returns the first change and the last one, or `None` when there is none.
    pub(crate) fn ends(&self) -> Option<(Change, Change)> {
        self.0.first().copied().zip(self.0.last().copied())
    }

    /// Returns where `position` in the text before these changes is after them, in time logarithmic in their number.
    pub(crate) fn map(&self, position: usize, bias: Bias) -> usize {
        let is_insertion_here = |change: &Change| change.start == position && change.removed == 0;
        let passed = self.0.partition_point(|change| change.end() <= position && !is_insertion_here(change));
        if let Some(change) = self.0.get(passed).filter(|change| change.start <= position) {
            return match bias {
                Bias::Left => change.new_start,
                Bias::Right => change.new_end(),
            };
        }
        let last_passed = passed.checked_sub(1).and_then(|index| self.0.get(index));
        last_passed.map_or(position, |change| change.new_end().saturating_add(position.saturating_sub(change.end())))
    }

    /// Returns whether what a change has put in, or the character after a deletion, is between `start` and `end` in the text after the changes.
    fn touches(&self, start: usize, end: usize) -> bool {
        let first = self.0.partition_point(|change| change.end_to_touch() <= start);
        self.0.get(first).is_some_and(|change| change.new_start < end)
    }
}

/// One replaced range, in bytes of the text before the change.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Change {
    /// Where the replaced range starts.
    pub(crate) start: usize,
    /// How many bytes were replaced.
    pub(crate) removed: usize,
    /// How many bytes replaced them.
    pub(crate) inserted: usize,
    /// Where what replaced them starts in the text after the version's changes.
    pub(crate) new_start: usize,
}

impl Change {
    /// Returns where the replaced range ends.
    pub(crate) const fn end(&self) -> usize {
        self.start.saturating_add(self.removed)
    }

    /// Returns where what replaced it ends in the text after the version's changes.
    pub(crate) const fn new_end(&self) -> usize {
        self.new_start.saturating_add(self.inserted)
    }

    /// Returns where the text ends that counts as touched by it: what it has put in, or the character after a deletion.
    const fn end_to_touch(&self) -> usize {
        let (new_end, after_one) = (self.new_end(), self.new_start.saturating_add(1));
        if new_end > after_one { new_end } else { after_one }
    }

    /// Returns the change that takes this one back.
    const fn reversed(&self) -> Self {
        Self { start: self.new_start, removed: self.inserted, inserted: self.removed, new_start: self.start }
    }
}

/// Makes the few `edits` in `before`, from the last to the first, so that each finds its range where it was.
fn rope_after_few(before: &TextSnapshot, edits: &[TextEdit]) -> Result<Rope, TextError> {
    let mut rope = before.rope().clone();
    for edit in edits.iter().rev() {
        let out_of_bounds = |_| TextError::OutOfBounds { end: edit.range.end, length: before.length() };
        let start = rope.try_byte_to_char(edit.range.start.get()).map_err(out_of_bounds)?;
        let end = rope.try_byte_to_char(edit.range.end.get()).map_err(out_of_bounds)?;
        rope.try_remove(start..end).map_err(out_of_bounds)?;
        rope.try_insert(start, &edit.text).map_err(out_of_bounds)?;
    }
    Ok(rope)
}

/// Puts the text together that the many `edits` make of `before`: what is between them, and what they put in.
fn rope_after_many(before: &TextSnapshot, edits: &[TextEdit]) -> Result<Rope, TextError> {
    let mut builder = RopeBuilder::new();
    let mut previous_end = ByteOffset::default();
    for edit in edits {
        builder.append(&before.text_in(previous_end..edit.range.start)?);
        builder.append(&edit.text);
        previous_end = edit.range.end;
    }
    builder.append(&before.text_in(previous_end..before.length())?);
    Ok(builder.finish())
}

/// Returns `length` as a signed length, saturating.
pub(crate) fn to_signed(length: usize) -> isize {
    isize::try_from(length).unwrap_or(isize::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/edited_text.rs"]
mod tests;
