//! The [`TextBuffer`] type.

use crate::{Bias, ByteOffset, TextEdit, TextError, TextSnapshot, TextVersion};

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
        let changes = edits
            .iter()
            .map(|edit| Change {
                start: edit.range.start.get(),
                removed: edit.range.end.get().saturating_sub(edit.range.start.get()),
                inserted: edit.text.len(),
            })
            .collect();
        self.history.push(VersionChanges { version, changes });
        self.snapshot = TextSnapshot::from_rope(rope, version);
        Ok(self.snapshot())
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
        let mapped = self.history.iter().filter(|changes| changes.version > from).fold(offset.get(), |position, changes| changes.map(position, bias));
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
    /// Returns where `position` in the text before these changes is after them.
    fn map(&self, position: usize, bias: Bias) -> usize {
        let mut removed_before = 0_usize;
        let mut inserted_before = 0_usize;
        for change in &self.changes {
            let change_end = change.start.saturating_add(change.removed);
            if position < change.start || (position == change.start && change.removed == 0 && bias == Bias::Left) {
                break;
            }
            if position >= change_end && !(position == change.start && change.removed == 0) {
                removed_before = removed_before.saturating_add(change.removed);
                inserted_before = inserted_before.saturating_add(change.inserted);
                continue;
            }
            let shifted_start = change.start.saturating_sub(removed_before).saturating_add(inserted_before);
            let is_after = bias == Bias::Right;
            return if is_after { shifted_start.saturating_add(change.inserted) } else { shifted_start };
        }
        position.saturating_sub(removed_before).saturating_add(inserted_before)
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
}

#[cfg(test)]
#[path = "../tests/unit/text_buffer.rs"]
mod tests;
