//! The [`TextSnapshot`] type.

use std::{borrow::Cow, ops::Range};

use ropey::{
    Rope, RopeSlice,
    iter::{Chars, Lines},
};

use crate::{ByteOffset, LineEnding, LineIndex, TextError, TextPosition, TextVersion};

/// An immutable view of a document's text at one version.
///
/// Cloning a snapshot is cheap: clones share the same rope, so a snapshot can be handed to a background task while the
/// buffer moves on.
#[derive(Debug, Clone, Eq)]
pub struct TextSnapshot {
    /// The text.
    rope: Rope,
    /// The version this snapshot was taken at.
    version: TextVersion,
}

impl PartialEq for TextSnapshot {
    /// Two clones of one snapshot are found equal without a look at their texts, however long these are, so that whoever keeps something for a text can ask
    /// for each frame whether it is still the same one.
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version && self.is_same_text(other)
    }
}

impl TextSnapshot {
    /// Creates a snapshot of `text` at `version`.
    pub fn new(text: &str, version: TextVersion) -> Self {
        Self { rope: Rope::from_str(text), version }
    }

    /// Returns the same text as one of `version`, however long it is without a look at it, for a text that was made ready before its version was known.
    #[must_use]
    pub fn at_version(self, version: TextVersion) -> Self {
        Self { version, ..self }
    }

    /// Returns the version this snapshot was taken at.
    pub const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns the length of the text in bytes.
    pub fn length(&self) -> ByteOffset {
        ByteOffset::new(self.rope.len_bytes())
    }

    /// Returns whether the text is `text`, whatever its version.
    pub fn has_text(&self, text: &str) -> bool {
        self.rope == text
    }

    /// Returns whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }

    /// Returns the number of lines: one more than the number of line breaks.
    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// Returns the last line.
    pub fn last_line(&self) -> LineIndex {
        LineIndex::new(self.rope.len_lines().saturating_sub(1))
    }

    /// Returns where `line` starts, or `None` past the last line.
    pub fn line_start(&self, line: LineIndex) -> Option<ByteOffset> {
        (line.get() < self.rope.len_lines()).then(|| self.rope.try_line_to_byte(line.get()).ok().map(ByteOffset::new)).flatten()
    }

    /// Returns where `line` ends, before its line break, or `None` past the last line.
    pub fn line_end(&self, line: LineIndex) -> Option<ByteOffset> {
        let start = self.line_start(line)?;
        let slice = self.rope.get_line(line.get())?;
        Some(ByteOffset::new(start.get().saturating_add(slice.len_bytes()).saturating_sub(line_break_length(slice))))
    }

    /// Returns the length of `line` in bytes, without its line break, or `None` past the last line.
    pub fn line_length(&self, line: LineIndex) -> Option<ByteOffset> {
        Some(ByteOffset::new(self.line_end(line)?.get().saturating_sub(self.line_start(line)?.get())))
    }

    /// Returns the text of `line` without its line break, or `None` past the last line. It is borrowed when the line is
    /// stored in one piece.
    pub fn line_text(&self, line: LineIndex) -> Option<Cow<'_, str>> {
        let slice = self.rope.get_byte_slice(self.line_start(line)?.get()..self.line_end(line)?.get())?;
        Some(slice_text(slice))
    }

    /// Returns the texts of the lines above `line`, nearest first, as [`Self::line_text`] returns them; from a line past the last, every line. Reading many
    /// lines this way is much faster than asking for each, as it does not look each one up from the start of the text.
    pub fn line_texts_above(&self, line: LineIndex) -> impl Iterator<Item = Cow<'_, str>> {
        let lines = self.rope.get_lines_at(line.get().min(self.rope.len_lines()));
        // Read backwards, an empty rope gives no lines, though it has one.
        let only_line = (self.is_empty() && line > LineIndex::default()).then_some(Cow::Borrowed(""));
        lines.map(Lines::reversed).into_iter().flatten().map(|slice| without_line_break(slice_text(slice))).chain(only_line)
    }

    /// Returns the lines from `line` on, each without its line break and with it, which the last one does not have. Reading many lines this way is much faster
    /// than asking for each.
    pub(crate) fn lines_from(&self, line: LineIndex) -> impl Iterator<Item = (RopeSlice<'_>, Option<LineEnding>)> {
        let lines = self.rope.get_lines_at(line.get()).into_iter().flatten();
        lines.map(|slice| {
            let length = slice.len_bytes().saturating_sub(line_break_length(slice));
            let line_break = slice.get_byte_slice(length..).and_then(|end| LineEnding::detect(&slice_text(end)));
            (slice.get_byte_slice(..length).unwrap_or(slice), line_break)
        })
    }

    /// Returns whether both texts are the same to the byte, whatever their versions.
    pub fn is_same_text(&self, other: &Self) -> bool {
        self.rope.is_instance(&other.rope) || self.rope == other.rope
    }

    /// Returns whether `range` of this text and `other_range` of `other` are the same to the byte. This is much faster than comparing their lines.
    pub(crate) fn has_same_bytes(&self, range: Range<ByteOffset>, other: &Self, other_range: Range<ByteOffset>) -> bool {
        let own = self.rope.get_byte_slice(range.start.get()..range.end.get());
        own.zip(other.rope.get_byte_slice(other_range.start.get()..other_range.end.get())).is_some_and(|(left, right)| left == right)
    }

    /// Returns whether the text has no character outside of ASCII.
    pub fn is_ascii(&self) -> bool {
        self.rope.chunks().all(str::is_ascii)
    }

    /// Returns the line `offset` is on; offsets past the end are on the last line.
    pub fn line_of(&self, offset: ByteOffset) -> LineIndex {
        let clamped = offset.get().min(self.rope.len_bytes());
        LineIndex::new(self.rope.try_byte_to_line(clamped).unwrap_or_else(|_| self.rope.len_lines().saturating_sub(1)))
    }

    /// Returns the line and offset in the line of `offset`.
    pub fn position_of(&self, offset: ByteOffset) -> TextPosition {
        let line = self.line_of(offset);
        let start = self.line_start(line).unwrap_or_default();
        TextPosition::new(line, ByteOffset::new(offset.get().min(self.rope.len_bytes()).saturating_sub(start.get())))
    }

    /// Returns the offset of `position`, kept inside the text: a line past the last is the last, and an offset past the
    /// end of its line is the end of the line. An offset inside a character moves to the character's start.
    pub fn offset_of(&self, position: TextPosition) -> ByteOffset {
        let line = position.line.min(self.last_line());
        let start = self.line_start(line).unwrap_or_default();
        let end = self.line_end(line).unwrap_or(start);
        self.floor_to_character(ByteOffset::new(start.get().saturating_add(position.offset_in_line.get()).min(end.get())))
    }

    /// Returns the text in `range`, borrowed when it is stored in one piece.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when the range is inverted, reaches past the end of the text, or has an end inside a
    /// multi-byte character.
    pub fn text_in(&self, range: Range<ByteOffset>) -> Result<Cow<'_, str>, TextError> {
        self.check_range(&range)?;
        let slice = self.rope.get_byte_slice(range.start.get()..range.end.get()).ok_or(TextError::NotCharacterBoundary { offset: range.start })?;
        Ok(slice_text(slice))
    }

    /// Returns the whole text.
    pub fn to_text(&self) -> String {
        self.rope.to_string()
    }

    /// Returns whether `offset` is inside the text and between two characters.
    pub fn is_character_boundary(&self, offset: ByteOffset) -> bool {
        offset.get() <= self.rope.len_bytes()
            && self.rope.try_byte_to_char(offset.get()).is_ok_and(|character| self.rope.try_char_to_byte(character).is_ok_and(|byte| byte == offset.get()))
    }

    /// Returns `offset` moved back to the start of the character it is in, and kept inside the text.
    pub fn floor_to_character(&self, offset: ByteOffset) -> ByteOffset {
        let clamped = offset.get().min(self.rope.len_bytes());
        let character = self.rope.try_byte_to_char(clamped).unwrap_or_default();
        ByteOffset::new(self.rope.try_char_to_byte(character).unwrap_or(clamped))
    }

    /// Returns how many characters start in `range`, each of its ends moved to the start of its character and kept inside the text; none in an inverted range.
    /// The text in it is not walked through, so this costs the same for the whole text as for a word.
    pub fn character_count_in(&self, range: Range<ByteOffset>) -> usize {
        let characters_before = |offset: ByteOffset| self.rope.try_byte_to_char(offset.get().min(self.rope.len_bytes())).unwrap_or_default();
        characters_before(range.end).saturating_sub(characters_before(range.start))
    }

    /// Returns the length of the text in UTF-16 code units, the unit platform text input counts in.
    pub fn utf16_length(&self) -> usize {
        self.rope.len_utf16_cu()
    }

    /// Returns `offset` counted in UTF-16 code units from the start, after moving it to the start of its character
    /// and inside the text.
    pub fn utf16_of(&self, offset: ByteOffset) -> usize {
        let character = self.rope.try_byte_to_char(self.floor_to_character(offset).get()).unwrap_or_default();
        self.rope.try_char_to_utf16_cu(character).unwrap_or_default()
    }

    /// Returns the byte offset of `units` UTF-16 code units from the start, kept inside the text; a count inside a
    /// surrogate pair gives the start of its character.
    pub fn offset_of_utf16(&self, units: usize) -> ByteOffset {
        let character = self.rope.try_utf16_cu_to_char(units.min(self.rope.len_utf16_cu())).unwrap_or_default();
        ByteOffset::new(self.rope.try_char_to_byte(character).unwrap_or_default())
    }

    /// Returns the character starting at `offset`, or `None` at the end of the text or inside a character.
    pub fn character_after(&self, offset: ByteOffset) -> Option<char> {
        self.chars_after(offset).next()
    }

    /// Returns the character ending at `offset`, or `None` at the start of the text or inside a character.
    pub fn character_before(&self, offset: ByteOffset) -> Option<char> {
        self.chars_before(offset).next()
    }

    /// Returns the characters from `offset` to the end of the text; none when `offset` is not a character boundary.
    pub fn chars_after(&self, offset: ByteOffset) -> impl Iterator<Item = char> + '_ {
        self.characters_at(offset).into_iter().flatten()
    }

    /// Returns the characters before `offset`, nearest first; none when `offset` is not a character boundary.
    pub fn chars_before(&self, offset: ByteOffset) -> impl Iterator<Item = char> + '_ {
        self.characters_at(offset).map(Chars::reversed).into_iter().flatten()
    }

    /// Returns the text's pieces in order, for code that scans the whole text without copying it.
    pub fn chunks(&self) -> impl Iterator<Item = &str> + '_ {
        self.rope.chunks()
    }

    /// Returns the piece of the text that holds the byte at `offset`, and where that piece starts, for code that reads
    /// the text piece by piece from any position without copying it, such as a parser. At the text's end it returns
    /// the last piece; past the end, `None`.
    pub fn chunk_at(&self, offset: ByteOffset) -> Option<(&str, ByteOffset)> {
        self.rope.get_chunk_at_byte(offset.get()).map(|(chunk, start, _, _)| (chunk, ByteOffset::new(start)))
    }

    /// Returns the rope, for the buffer that makes the next version from it.
    pub(crate) const fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Creates a snapshot of `rope` at `version`.
    pub(crate) const fn from_rope(rope: Rope, version: TextVersion) -> Self {
        Self { rope, version }
    }

    /// Checks that `range` is ordered, inside the text, and on character boundaries.
    pub(crate) fn check_range(&self, range: &Range<ByteOffset>) -> Result<(), TextError> {
        if range.start > range.end {
            return Err(TextError::InvertedRange { start: range.start, end: range.end });
        }
        if range.end > self.length() {
            return Err(TextError::OutOfBounds { end: range.end, length: self.length() });
        }
        if let Some(offset) = [range.start, range.end].into_iter().find(|offset| !self.is_character_boundary(*offset)) {
            return Err(TextError::NotCharacterBoundary { offset });
        }
        Ok(())
    }

    /// Returns a character iterator positioned at `offset`, or `None` when it is not a character boundary.
    fn characters_at(&self, offset: ByteOffset) -> Option<Chars<'_>> {
        if !self.is_character_boundary(offset) {
            return None;
        }
        self.rope.get_chars_at(self.rope.try_byte_to_char(offset.get()).ok()?)
    }
}

/// Returns the number of bytes `line`'s line break takes at its end.
fn line_break_length(line: RopeSlice<'_>) -> usize {
    let length = line.len_chars();
    match (length.checked_sub(2).and_then(|index| line.get_char(index)), length.checked_sub(1).and_then(|index| line.get_char(index))) {
        (Some('\r'), Some('\n')) => 2,
        (_, Some('\n' | '\r')) => 1,
        _ => 0,
    }
}

/// Returns the text of `slice`, borrowed when it is stored in one piece.
fn slice_text(slice: RopeSlice<'_>) -> Cow<'_, str> {
    slice.as_str().map_or_else(|| Cow::Owned(slice.to_string()), Cow::Borrowed)
}

/// Returns `text`, a line, without the line break at its end.
fn without_line_break(text: Cow<'_, str>) -> Cow<'_, str> {
    let length = text.strip_suffix("\r\n").or_else(|| text.strip_suffix(['\n', '\r'])).unwrap_or(&text).len();
    match text {
        Cow::Borrowed(line) => Cow::Borrowed(line.get(..length).unwrap_or(line)),
        Cow::Owned(mut line) => {
            line.truncate(length);
            Cow::Owned(line)
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_snapshot.rs"]
mod tests;
