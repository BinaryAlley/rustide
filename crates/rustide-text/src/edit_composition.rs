//! Composing edits that follow each other into one set of edits that does the same.

use std::{mem, vec};

use crate::{ByteOffset, TextEdit, TextError};

/// Returns the one set of edits that turns a text into what applying `changes` one after another makes of it. The ranges of each change refer to the text the
/// changes before it leave, and are in order, without overlapping; those of the result refer to the text before the first change. What a later change takes
/// back does not appear, so the texts between never have to exist.
///
/// The time it takes grows with the number of edits in `changes`, not with the length of the text.
///
/// # Errors
///
/// Returns a [`TextError`] when a range is inverted or ends inside a character that an earlier change inserted, or when the edits of one change overlap or
/// are out of order. Ranges that do not fit the text itself are found when the result is applied.
pub fn compose_edits<'text>(changes: impl IntoIterator<Item = &'text [TextEdit]>) -> Result<Vec<TextEdit>, TextError> {
    let mut composed: Vec<Vec<Segment<'text>>> = changes.into_iter().map(segments_of).collect::<Result<_, TextError>>()?;
    // Neighbors are joined pairwise, so every edit is looked at once per halving and not once per change.
    while composed.len() > 1 {
        let mut pairs = mem::take(&mut composed).into_iter();
        while let Some(first) = pairs.next() {
            composed.push(match pairs.next() {
                Some(second) => compose(first, second)?,
                None => first,
            });
        }
    }
    Ok(edits_of(composed.into_iter().flatten()))
}

/// What a change does with the next part of a text. What follows the last segment is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Segment<'text> {
    /// This many bytes stay as they are.
    Keep(usize),
    /// This many bytes are removed.
    Delete(usize),
    /// This text comes in here.
    Insert(&'text str),
}

impl Segment<'_> {
    /// Returns how many bytes it keeps, removes or inserts.
    const fn length(self) -> usize {
        match self {
            Self::Keep(length) | Self::Delete(length) => length,
            Self::Insert(text) => text.len(),
        }
    }
}

/// Returns the segments of one change.
fn segments_of(edits: &[TextEdit]) -> Result<Vec<Segment<'_>>, TextError> {
    let mut segments = Vec::with_capacity(edits.len().saturating_mul(3));
    let mut position = ByteOffset::default();
    for edit in edits {
        let (start, end) = (edit.range.start, edit.range.end);
        if start > end {
            return Err(TextError::InvertedRange { start, end });
        }
        if start < position {
            return Err(TextError::OverlappingEdits { offset: start });
        }
        push(&mut segments, Segment::Keep(start.get().saturating_sub(position.get())));
        push(&mut segments, Segment::Delete(end.get().saturating_sub(start.get())));
        push(&mut segments, Segment::Insert(&edit.text));
        position = end;
    }
    Ok(segments)
}

/// Returns the segments that do what `first` and then `second` do.
fn compose<'text>(first: Vec<Segment<'text>>, second: Vec<Segment<'text>>) -> Result<Vec<Segment<'text>>, TextError> {
    let mut composed = Vec::with_capacity(first.len().saturating_add(second.len()));
    let (mut earlier, mut later) = (SegmentReader::new(first), SegmentReader::new(second));
    loop {
        // What the first change removed the second never saw, and what the second inserts the first never saw.
        if let Some(removed @ Segment::Delete(_)) = earlier.next {
            push(&mut composed, removed);
            earlier.advance();
            continue;
        }
        if let Some(inserted @ Segment::Insert(_)) = later.next {
            push(&mut composed, inserted);
            later.advance();
            continue;
        }
        if earlier.next.is_none() && later.next.is_none() {
            return Ok(composed);
        }
        let length = earlier.next_length().min(later.next_length());
        match (earlier.read(length)?, later.read(length)?) {
            (Segment::Insert(_), Segment::Delete(_)) => {}
            (Segment::Keep(_), Segment::Delete(removed)) => push(&mut composed, Segment::Delete(removed)),
            (segment, _) => push(&mut composed, segment),
        }
    }
}

/// Reads the segments of one change in parts of any length.
struct SegmentReader<'text> {
    /// The segments after the next one.
    rest: vec::IntoIter<Segment<'text>>,
    /// The next segment, or what is left of it; `None` when the rest of the text is kept.
    next: Option<Segment<'text>>,
    /// How many bytes were read.
    position: usize,
}

impl<'text> SegmentReader<'text> {
    /// Creates a reader at the start of `segments`.
    fn new(segments: Vec<Segment<'text>>) -> Self {
        let mut rest = segments.into_iter();
        let next = rest.next();
        Self { rest, next, position: 0 }
    }

    /// Goes to the next segment, leaving out what is left of this one.
    fn advance(&mut self) {
        self.next = self.rest.next();
    }

    /// Returns how many bytes the next segment is about: without limit when the rest of the text is kept.
    const fn next_length(&self) -> usize {
        match self.next {
            Some(segment) => segment.length(),
            None => usize::MAX,
        }
    }

    /// Reads `length` bytes, at most those of the next segment.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::NotCharacterBoundary`] when that ends inside a character of an inserted text.
    fn read(&mut self, length: usize) -> Result<Segment<'text>, TextError> {
        let Some(segment) = self.next else { return Ok(Segment::Keep(length)) };
        self.position = self.position.saturating_add(length);
        let left = segment.length().saturating_sub(length);
        let (part, remaining) = match segment {
            Segment::Keep(_) => (Segment::Keep(length), Segment::Keep(left)),
            Segment::Delete(_) => (Segment::Delete(length), Segment::Delete(left)),
            Segment::Insert(text) => {
                let (read, remaining) =
                    text.split_at_checked(length).ok_or_else(|| TextError::NotCharacterBoundary { offset: ByteOffset::new(self.position) })?;
                (Segment::Insert(read), Segment::Insert(remaining))
            }
        };
        if left == 0 {
            self.advance();
        } else {
            self.next = Some(remaining);
        }
        Ok(part)
    }
}

/// Adds `segment` to `segments`, joined with the last one when both keep or both remove; one about no bytes is left out.
fn push<'text>(segments: &mut Vec<Segment<'text>>, segment: Segment<'text>) {
    match (segments.last_mut(), segment) {
        (Some(Segment::Keep(last)), Segment::Keep(length)) | (Some(Segment::Delete(last)), Segment::Delete(length)) => *last = last.saturating_add(length),
        _ if segment.length() == 0 => {}
        _ => segments.push(segment),
    }
}

/// Returns `segments` as edits: what is removed and inserted at one place is one edit.
fn edits_of<'text>(segments: impl Iterator<Item = Segment<'text>>) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    let mut position = 0_usize;
    let mut open: Option<TextEdit> = None;
    for segment in segments {
        match segment {
            Segment::Keep(length) => {
                edits.extend(open.take());
                position = position.saturating_add(length);
            }
            Segment::Delete(length) => {
                let edit = open.get_or_insert_with(|| TextEdit::insert(ByteOffset::new(position), String::new()));
                position = position.saturating_add(length);
                edit.range.end = ByteOffset::new(position);
            }
            Segment::Insert(text) => open.get_or_insert_with(|| TextEdit::insert(ByteOffset::new(position), String::new())).text.push_str(text),
        }
    }
    edits.extend(open);
    edits
}

#[cfg(test)]
#[path = "../tests/unit/edit_composition.rs"]
mod tests;
