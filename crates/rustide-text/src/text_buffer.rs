//! The [`TextBuffer`] type.

use std::ops::Range;

use crate::{
    Bias, ByteOffset, ChangedPlace, ChangedPlaces, EditedText, TextChange, TextEdit, TextError, TextSnapshot, TextVersion,
    edit_composition::{compose_changes, compose_places},
    edited_text::{TextChanges, to_signed},
    side_mapping::Replacement,
};

/// A document's changing text: the current snapshot, and how each version changed from the one before, so positions
/// computed for an older version can be mapped to the current one (AGENTS.md rule 25).
#[derive(Debug, Clone)]
pub struct TextBuffer {
    /// The current text.
    snapshot: TextSnapshot,
    /// The version of the text that the buffer was created with. An older one is of another text, which was there before.
    first_version: TextVersion,
    /// The changes that made each version after the first, oldest first.
    history: Vec<VersionChanges>,
}

impl TextBuffer {
    /// Creates a buffer holding `text` at the first version.
    pub fn new(text: &str) -> Self {
        Self::from_snapshot(TextSnapshot::new(text, TextVersion::default()))
    }

    /// Creates a buffer holding `snapshot` at its version, which knows no version before that.
    pub const fn from_snapshot(snapshot: TextSnapshot) -> Self {
        Self { first_version: snapshot.version(), snapshot, history: Vec::new() }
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
        self.put(&EditedText::new(&self.snapshot, edits)?)
    }

    /// Makes `edited` the text, as one new version, and returns its snapshot. This takes no longer for many edits than for one.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::OtherVersion`] when it was worked out for another version than the current one; the buffer is then unchanged.
    pub fn put(&mut self, edited: &EditedText) -> Result<TextSnapshot, TextError> {
        let (version, current) = (edited.before().version(), self.version());
        if version != current {
            return Err(TextError::OtherVersion { version, current });
        }
        self.snapshot = edited.after().clone();
        self.history.push(VersionChanges { version: self.version(), changes: edited.changes().clone() });
        Ok(self.snapshot())
    }

    /// Returns how the current text differs from the text at version `from`: one range that covers every change made
    /// since, or `None` when nothing changed.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer, or older than its first version.
    pub fn changed_since(&self, from: TextVersion) -> Result<Option<TextChange>, TextError> {
        self.check_known(from)?;

        // Walking back from the current text, each version's changes leave a common prefix and suffix with the text
        // before them; the prefix and suffix that every version left are unchanged across all of them.
        let mut new_length = self.snapshot.length().get();
        let mut unchanged_prefix = usize::MAX;
        let mut unchanged_suffix = usize::MAX;
        let mut has_changes = false;
        for version in self.history.iter().rev().take_while(|changes| changes.version > from) {
            let Some((first, last)) = version.changes.ends() else { continue };
            has_changes = true;
            let last_new_end = last.new_end();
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

    /// Returns how the current text differs from the text at version `from`, every place that changed since by itself and all of them as one range, or `None`
    /// when nothing changed. Changes of several versions that touch are one place. The time it takes grows with the number of edits made since, and no text is
    /// read.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer, or older than its first version.
    pub fn changed_places_since(&self, from: TextVersion) -> Result<Option<ChangedPlaces>, TextError> {
        let Some(whole) = self.changed_since(from)? else { return Ok(None) };
        let offsets = |range: Range<usize>| ByteOffset::new(range.start)..ByteOffset::new(range.end);
        let places = self.places_since(from)?.into_iter().map(|place| ChangedPlace { old: offsets(place.old), new: offsets(place.new) });
        Ok(Some(ChangedPlaces { whole, places: places.collect() }))
    }

    /// Returns the edits that make the text at version `from` into the current text: every place that changed since by itself, with the text it has now.
    /// Their ranges refer to the text at `from` and are in order, without overlapping. Changes of several versions that touch are one edit, and what a
    /// later version took back does not appear; nothing changed gives no edits.
    ///
    /// The time it takes grows with the number of edits made since and with the text they left, not with the length of the text or with what is between
    /// the edits, as it does for the one range of [`Self::changed_since`].
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer, or older than its first version.
    pub fn edits_since(&self, from: TextVersion) -> Result<Vec<TextEdit>, TextError> {
        self.check_known(from)?;

        let later = self.history.partition_point(|changes| changes.version <= from);
        compose_changes(self.history.iter().skip(later).map(|version| &version.changes), &self.snapshot)
    }

    /// Returns the places of the edits that [`Self::edits_since`] returns, without copying the text that is there now.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer, or older than its first version.
    pub(crate) fn places_since(&self, from: TextVersion) -> Result<Vec<Replacement>, TextError> {
        self.check_known(from)?;

        let later = self.history.partition_point(|changes| changes.version <= from);
        compose_places(self.history.iter().skip(later).map(|version| &version.changes))
    }

    /// Returns where `offset`, a position in the text at version `from`, is now. A position inside text that was
    /// replaced moves to the replaced range's start; one exactly where text was inserted keeps to `bias`'s side.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::UnknownVersion`] when `from` is newer than the buffer, or older than its first version.
    pub fn map_offset(&self, offset: ByteOffset, from: TextVersion, bias: Bias) -> Result<ByteOffset, TextError> {
        self.check_known(from)?;

        let later = self.history.partition_point(|changes| changes.version <= from);
        let mapped = self.history.iter().skip(later).fold(offset.get(), |position, version| version.changes.map(position, bias));
        Ok(ByteOffset::new(mapped))
    }

    /// Checks that `version` is one that the text of this buffer has had.
    fn check_known(&self, version: TextVersion) -> Result<(), TextError> {
        let is_known = (self.first_version..=self.version()).contains(&version);
        if is_known { Ok(()) } else { Err(TextError::UnknownVersion { version, current: self.version() }) }
    }
}

/// The changes that made one version.
#[derive(Debug, Clone)]
struct VersionChanges {
    /// The version they made.
    version: TextVersion,
    /// The changes, in order, in the text before them.
    changes: TextChanges,
}

#[cfg(test)]
#[path = "../tests/unit/text_buffer.rs"]
mod tests;
