//! The [`TextBuffer`] type.

use crate::{Bias, ByteOffset, TextChange, TextEdit, TextError, TextSnapshot, TextVersion};

/// A document's changing text: the current snapshot, and how each version changed from the one before, so positions
/// computed for an older version can be mapped to the current one (AGENTS.md rule 25).
#[derive(Debug, Clone)]
pub struct TextBuffer {
    /// The current text.
    snapshot: TextSnapshot,
    /// The changes that made each version after the first, oldest first.
    history: Vec<VersionChanges>,
}

impl TextBuffer {
    /// Creates a buffer holding `text` at the first version.
    pub fn new(text: &str) -> Self {
        Self { snapshot: TextSnapshot::new(text, TextVersion::default()), history: Vec::new() }
    }

    /// Returns the current text.
    pub fn snapshot(&self) -> TextSnapshot {
        self.snapshot.clone()
    }

    /// Returns the current version.
    pub const fn version(&self) -> TextVersion {
        self.snapshot.version()
    }

    /// Applies `edits` together as one new version and returns its snapshot. The ranges refer to the text before the
    /// change and are in order, without overlapping. No edits leave the version as it is.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when a range is inverted, outside the text or inside a character, or when the edits
    /// overlap or are out of order; the buffer is then unchanged.
    pub fn apply(&mut self, edits: &[TextEdit]) -> Result<TextSnapshot, TextError> {
        if edits.is_empty() {
            return Ok(self.snapshot());
        }
        let mut previous_end = ByteOffset::default();
        for edit in edits {
            self.snapshot.check_range(&edit.range)?;
            if edit.range.start < previous_end {
                return Err(TextError::OverlappingEdits { offset: edit.range.start });
            }
            previous_end = edit.range.end;
        }
        let mut rope = self.snapshot.rope().clone();
        for edit in edits.iter().rev() {
            let out_of_bounds = |_| TextError::OutOfBounds { end: edit.range.end, length: self.snapshot.length() };
            let start = rope.try_byte_to_char(edit.range.start.get()).map_err(out_of_bounds)?;
            let end = rope.try_byte_to_char(edit.range.end.get()).map_err(out_of_bounds)?;
            rope.try_remove(start..end).map_err(out_of_bounds)?;
            rope.try_insert(start, &edit.text).map_err(out_of_bounds)?;
        }
        let version = self.version().next();
        let mut growth = 0_isize;
        let changes = edits
            .iter()
            .map(|edit| {
                let start = edit.range.start.get();
                let removed = edit.range.end.get().saturating_sub(start);
                let change = Change { start, removed, inserted: edit.text.len(), new_start: start.saturating_add_signed(growth) };
                growth = growth.saturating_add(to_signed(edit.text.len())).saturating_sub(to_signed(removed));
                change
            })
            .collect();
        self.history.push(VersionChanges { version, changes });
        self.snapshot = TextSnapshot::from_rope(rope, version);
        Ok(self.snapshot())
    }

    /// Returns how the current text differs from the text at version `from`: one range that covers every change made
    /// since, or `None` when nothing changed.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer.
    pub fn changed_since(&self, from: TextVersion) -> Result<Option<TextChange>, TextError> {
        if from > self.version() {
            return Err(TextError::UnknownVersion { version: from, current: self.version() });
        }
        // Walking back from the current text, each version's changes leave a common prefix and suffix with the text
        // before them; the prefix and suffix that every version left are unchanged across all of them.
        let mut new_length = self.snapshot.length().get();
        let mut unchanged_prefix = usize::MAX;
        let mut unchanged_suffix = usize::MAX;
        let mut has_changes = false;
        for version in self.history.iter().rev().take_while(|changes| changes.version > from) {
            let (Some(first), Some(last)) = (version.changes.first(), version.changes.last()) else { continue };
            has_changes = true;
            let last_new_end = last.new_start.saturating_add(last.inserted);
            let growth = to_signed(last_new_end).saturating_sub(to_signed(last.end()));
            unchanged_prefix = unchanged_prefix.min(first.start);
            unchanged_suffix = unchanged_suffix.min(new_length.saturating_sub(last_new_end));
            new_length = new_length.saturating_add_signed(growth.saturating_neg());
        }
        if !has_changes {
            return Ok(None);
        }
        let old_length = new_length;
        let start = unchanged_prefix;
        let old_end = old_length.saturating_sub(unchanged_suffix).max(start);
        let new_end = self.snapshot.length().get().saturating_sub(unchanged_suffix).max(start);
        Ok(Some(TextChange { start: ByteOffset::new(start), old_end: ByteOffset::new(old_end), new_end: ByteOffset::new(new_end) }))
    }

    /// Returns where `offset`, a position in the text at version `from`, is now. A position inside text that was
    /// replaced moves to the replaced range's start; one exactly where text was inserted keeps to `bias`'s side.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer.
    pub fn map_offset(&self, offset: ByteOffset, from: TextVersion, bias: Bias) -> Result<ByteOffset, TextError> {
        if from > self.version() {
            return Err(TextError::UnknownVersion { version: from, current: self.version() });
        }
        let later = self.history.partition_point(|changes| changes.version <= from);
        let mapped = self.history.iter().skip(later).fold(offset.get(), |position, changes| changes.map(position, bias));
        Ok(ByteOffset::new(mapped))
    }
}

/// The changes that made one version.
#[derive(Debug, Clone)]
struct VersionChanges {
    /// The version they made.
    version: TextVersion,
    /// The changes, in order, in the text before them.
    changes: Vec<Change>,
}

impl VersionChanges {
    /// Returns where `position` in the text before these changes is after them, in time logarithmic in their number.
    fn map(&self, position: usize, bias: Bias) -> usize {
        let is_insertion_here = |change: &Change| change.start == position && change.removed == 0;
        let passed = self.changes.partition_point(|change| change.end() <= position && !is_insertion_here(change));
        if let Some(change) = self.changes.get(passed).filter(|change| change.start <= position) {
            return match bias {
                Bias::Left => change.new_start,
                Bias::Right => change.new_start.saturating_add(change.inserted),
            };
        }
        let last_passed = passed.checked_sub(1).and_then(|index| self.changes.get(index));
        last_passed.map_or(position, |change| change.new_start.saturating_add(change.inserted).saturating_add(position.saturating_sub(change.end())))
    }
}

/// One replaced range, in bytes of the text before the change.
#[derive(Debug, Clone, Copy)]
struct Change {
    /// Where the replaced range starts.
    start: usize,
    /// How many bytes were replaced.
    removed: usize,
    /// How many bytes replaced them.
    inserted: usize,
    /// Where what replaced them starts in the text after the version's changes.
    new_start: usize,
}

impl Change {
    /// Returns where the replaced range ends.
    const fn end(&self) -> usize {
        self.start.saturating_add(self.removed)
    }
}

/// Returns `length` as a signed length, saturating.
fn to_signed(length: usize) -> isize {
    isize::try_from(length).unwrap_or(isize::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/text_buffer.rs"]
mod tests;
