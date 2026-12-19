//! The [`ReversibleEdits`] type.

use std::{mem, ops::Range};

use crate::{ByteOffset, TextEdit, TextError};

/// Edits made together in a text that is in no buffer, such as that of a file, with those that take them back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReversibleEdits {
    /// The edits, in the text before them.
    edits: Vec<TextEdit>,
    /// The edits that take them back, in the text after them.
    inverse: Vec<TextEdit>,
}

impl ReversibleEdits {
    /// Finds out what takes back `edits` of `text`. Their ranges refer to the text before all of them and are in order, without overlapping.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order.
    pub fn new(text: &str, edits: Vec<TextEdit>) -> Result<Self, TextError> {
        let mut inverse = Vec::with_capacity(edits.len());
        let (mut previous_end, mut new_length) = (0_usize, 0_usize);
        for edit in &edits {
            let removed = part_between(text, previous_end, &edit.range)?.1;
            let start = new_length.saturating_add(edit.range.start.get().saturating_sub(previous_end));
            new_length = start.saturating_add(edit.text.len());
            inverse.push(TextEdit::new(ByteOffset::new(start)..ByteOffset::new(new_length), removed));
            previous_end = edit.range.end.get();
        }
        Ok(Self { edits, inverse })
    }

    /// Returns the edits, in the text before them.
    pub fn edits(&self) -> &[TextEdit] {
        &self.edits
    }

    /// Returns the edits that take them back, in the text after them.
    pub fn inverse(&self) -> &[TextEdit] {
        &self.inverse
    }

    /// Returns the edits that take these back, which these take back in turn.
    #[must_use]
    pub fn reversed(mut self) -> Self {
        mem::swap(&mut self.edits, &mut self.inverse);
        self
    }
}

/// Returns `text` after `edits`, whose ranges refer to the text before all of them and are in order, without overlapping.
///
/// # Errors
///
/// Returns a [`TextError`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order.
pub fn apply_edits(text: &str, edits: &[TextEdit]) -> Result<String, TextError> {
    let inserted_length = edits.iter().fold(0_usize, |length, edit| length.saturating_add(edit.text.len()));
    let mut changed = String::with_capacity(text.len().saturating_add(inserted_length));
    let mut previous_end = 0_usize;
    for edit in edits {
        changed.push_str(part_between(text, previous_end, &edit.range)?.0);
        changed.push_str(&edit.text);
        previous_end = edit.range.end.get();
    }
    changed.push_str(text.get(previous_end..).unwrap_or_default());
    Ok(changed)
}

/// Returns the part of `text` from `previous_end`, where the edit before ends, to `range`, and the part in `range`.
fn part_between<'text>(text: &'text str, previous_end: usize, range: &Range<ByteOffset>) -> Result<(&'text str, &'text str), TextError> {
    let Range { start, end } = range.clone();
    if start > end {
        return Err(TextError::InvertedRange { start, end });
    }
    if end.get() > text.len() {
        return Err(TextError::OutOfBounds { end, length: ByteOffset::new(text.len()) });
    }
    if start.get() < previous_end {
        return Err(TextError::OverlappingEdits { offset: start });
    }
    let inside_a_character = |offset| TextError::NotCharacterBoundary { offset };
    let kept = text.get(previous_end..start.get()).ok_or_else(|| inside_a_character(start))?;
    let replaced = text.get(start.get()..end.get()).ok_or_else(|| inside_a_character(end))?;
    Ok((kept, replaced))
}

#[cfg(test)]
#[path = "../tests/unit/reversible_edits.rs"]
mod tests;
