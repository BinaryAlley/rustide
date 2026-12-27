//! The [`TextToChange`] type, and the [`PreparedChange`] made of it.

use rustide_text::{ByteOffset, EditedText, TextBuffer, TextEdit, TextSnapshot};

use crate::{EditorError, text_followers::TextFollowers, undo_history::RegionReach};

/// A document's text with what follows it, as a feature takes it to a background thread to work out a change of many places there
/// ([`crate::EditorModel::text_to_change`]). Taking it is quick, and the document can be edited meanwhile.
#[derive(Debug, Clone)]
pub struct TextToChange {
    /// The text.
    snapshot: TextSnapshot,
    /// What follows it.
    followers: TextFollowers,
    /// Counts what has changed in the document beside the text.
    revision: u64,
    /// Counts what was found out about the text since, such as its colors.
    findings: u64,
}

impl TextToChange {
    /// Takes `snapshot` with `followers`, the document being at `revision`, and at `findings` for what was found out about the text.
    pub(crate) const fn new(snapshot: TextSnapshot, followers: TextFollowers, (revision, findings): (u64, u64)) -> Self {
        Self { snapshot, followers, revision, findings }
    }

    /// Returns the text.
    pub const fn snapshot(&self) -> &TextSnapshot {
        &self.snapshot
    }

    /// Works out everything that follows when `edits` are made. Their ranges refer to the text before all of them and are in order, without overlapping. This
    /// takes time in proportion to their number.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order.
    pub fn change(self, edits: Vec<TextEdit>) -> Result<PreparedChange, EditorError> {
        let Self { snapshot, followers: before, revision, findings } = self;
        let edited = EditedText::new(&snapshot, &edits)?;
        let mut buffer = TextBuffer::from_snapshot(snapshot.clone());
        buffer.put(&edited)?;
        let was_classified = before.is_classified;
        let mut followers = before;
        followers.follow(&edits, &edited, &buffer, RegionReach::StaysCollapsed);
        followers.classifications.find_brackets(edited.after());
        let (inverse, changes_text) = inverse_of(&edits, &snapshot)?;
        Ok(PreparedChange { edits, inverse, changes_text, edited, followers, was_classified, revision, findings })
    }
}

/// A change of many places in a document, worked out in the background with everything that follows from it, so that the document takes it over at once
/// ([`crate::EditorModel::put_change`]), however many places there are.
#[derive(Debug, Clone)]
pub struct PreparedChange {
    /// The edits, in the text before them.
    pub(crate) edits: Vec<TextEdit>,
    /// The edits that take them back, in the text after them.
    pub(crate) inverse: Vec<TextEdit>,
    /// Whether the text after them is another one.
    pub(crate) changes_text: bool,
    /// The text after them.
    pub(crate) edited: EditedText,
    /// What follows that text.
    pub(crate) followers: TextFollowers,
    /// Whether the classifications that these followed from were worked out for exactly the text before the change.
    pub(crate) was_classified: bool,
    /// Counts what had changed in the document beside the text when the change was begun.
    pub(crate) revision: u64,
    /// Counts what had been found out about the text by then.
    pub(crate) findings: u64,
}

impl PreparedChange {
    /// Returns whether there is nothing to change.
    pub const fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// Returns the edits, for another model with the same text, for which nothing else of the change was worked out.
    pub fn into_edits(self) -> Vec<TextEdit> {
        self.edits
    }

    /// Returns the change without what takes it back, for a model that keeps no steps ([`crate::EditorModel::follow_change`]).
    #[must_use]
    pub fn without_way_back(self) -> Self {
        Self { inverse: Vec::new(), ..self }
    }

    /// Returns the text before the change.
    pub const fn before(&self) -> &TextSnapshot {
        self.edited.before()
    }
}

/// Returns the edits that take `edits` of `snapshot` back, and whether the text is another one after `edits`, which it counts as when there are none.
///
/// # Errors
///
/// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character.
pub(crate) fn inverse_of(edits: &[TextEdit], snapshot: &TextSnapshot) -> Result<(Vec<TextEdit>, bool), EditorError> {
    let mut inverse = Vec::with_capacity(edits.len());
    let mut changes_text = edits.is_empty();
    let (mut removed_before, mut inserted_before) = (0_usize, 0_usize);
    for edit in edits {
        let removed = snapshot.text_in(edit.range.clone())?.into_owned();
        changes_text |= removed != edit.text;
        let start = edit.range.start.get().saturating_sub(removed_before).saturating_add(inserted_before);
        removed_before = removed_before.saturating_add(removed.len());
        inserted_before = inserted_before.saturating_add(edit.text.len());
        inverse.push(TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(edit.text.len())), removed));
    }
    Ok((inverse, changes_text))
}

#[cfg(test)]
#[path = "../tests/unit/text_to_change.rs"]
mod tests;
