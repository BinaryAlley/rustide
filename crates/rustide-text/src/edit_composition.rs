//! Composing edits that follow each other into one set of edits that does the same.

use std::{borrow::Cow, mem, vec};

use crate::{ByteOffset, TextEdit, TextError, TextSnapshot, edited_text::TextChanges, side_mapping::Replacement};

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
    let composed = compose_all(changes.into_iter().map(segments_of).collect::<Result<_, TextError>>()?)?;
    edits_of(composed, |text, _| Ok(Cow::Borrowed(text)))
}

/// Returns the one set of edits that turns a text into `after`, which `changes` made of it one after another, as [`compose_edits`] returns it for the edits
/// of those changes. Of each change only the places are known, so what the edits put in is read from `after`, and nothing of the text between them is.
///
/// # Errors
///
/// Returns a [`TextError`] when `after` is not the text that `changes` leave.
pub(crate) fn compose_changes<'changes>(changes: impl IntoIterator<Item = &'changes TextChanges>, after: &TextSnapshot) -> Result<Vec<TextEdit>, TextError> {
    let composed = compose_all(changes.into_iter().map(segments_of_changes).collect())?;
    edits_of(composed, |InsertedLength(length), start| after.text_in(start..ByteOffset::new(start.get().saturating_add(length))))
}

/// Returns the places that [`compose_changes`] returns the edits of, without reading what is there now.
///
/// # Errors
///
/// Returns a [`TextError`] when a change does not fit what those before it leave.
pub(crate) fn compose_places<'changes>(changes: impl IntoIterator<Item = &'changes TextChanges>) -> Result<Vec<Replacement>, TextError> {
    let mut places: Vec<Replacement> = Vec::new();
    let (mut position, mut position_after) = (0_usize, 0_usize);
    let mut is_open = false;
    for segment in compose_all(changes.into_iter().map(segments_of_changes).collect())? {
        let (old_start, new_start) = (position, position_after);
        match segment {
            Segment::Keep(length) => {
                position = position.saturating_add(length);
                position_after = position_after.saturating_add(length);
                is_open = false;
                continue;
            }
            Segment::Delete(length) => position = position.saturating_add(length),
            Segment::Insert(InsertedLength(length)) => position_after = position_after.saturating_add(length),
        }
        match places.last_mut().filter(|_| is_open) {
            Some(place) => (place.old.end, place.new.end) = (position, position_after),
            None => places.push(Replacement { old: old_start..position, new: new_start..position_after }),
        }
        is_open = true;
    }
    Ok(places)
}

/// What a change puts into a text at one place, as composing changes needs it: the text itself, or only how long it is.
trait Inserted: Copy {
    /// Returns how many bytes it has.
    fn length(self) -> usize;

    /// Returns its first `length` bytes and the rest, or `None` when that is more than it has or ends inside a character.
    fn split(self, length: usize) -> Option<(Self, Self)>;
}

impl Inserted for &str {
    fn length(self) -> usize {
        self.len()
    }

    fn split(self, length: usize) -> Option<(Self, Self)> {
        self.split_at_checked(length)
    }
}

/// How many bytes a change put into a text at one place, of which the text itself is not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InsertedLength(usize);

impl Inserted for InsertedLength {
    fn length(self) -> usize {
        self.0
    }

    fn split(self, length: usize) -> Option<(Self, Self)> {
        Some((Self(length), Self(self.0.checked_sub(length)?)))
    }
}

/// What a change does with the next part of a text. What follows the last segment is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Segment<Text> {
    /// This many bytes stay as they are.
    Keep(usize),
    /// This many bytes are removed.
    Delete(usize),
    /// This comes in here.
    Insert(Text),
}

impl<Text: Inserted> Segment<Text> {
    /// Returns how many bytes it keeps, removes or inserts.
    fn length(self) -> usize {
        match self {
            Self::Keep(length) | Self::Delete(length) => length,
            Self::Insert(inserted) => inserted.length(),
        }
    }
}

/// Returns the segments of one change.
fn segments_of(edits: &[TextEdit]) -> Result<Vec<Segment<&str>>, TextError> {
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
        push(&mut segments, Segment::Insert(edit.text.as_str()));
        position = end;
    }
    Ok(segments)
}

/// Returns the segments of one change of which only the places are known, which are in order.
fn segments_of_changes(changes: &TextChanges) -> Vec<Segment<InsertedLength>> {
    let mut segments = Vec::with_capacity(changes.all().len().saturating_mul(3));
    let mut position = 0_usize;
    for change in changes.all() {
        push(&mut segments, Segment::Keep(change.start.saturating_sub(position)));
        push(&mut segments, Segment::Delete(change.removed));
        push(&mut segments, Segment::Insert(InsertedLength(change.inserted)));
        position = change.end();
    }
    segments
}

/// Returns the segments that do what the changes with the segments `composed` do one after another.
fn compose_all<Text: Inserted>(mut composed: Vec<Vec<Segment<Text>>>) -> Result<Vec<Segment<Text>>, TextError> {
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
    Ok(composed.pop().unwrap_or_default())
}

/// Returns the segments that do what `first` and then `second` do.
fn compose<Text: Inserted>(first: Vec<Segment<Text>>, second: Vec<Segment<Text>>) -> Result<Vec<Segment<Text>>, TextError> {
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
struct SegmentReader<Text> {
    /// The segments after the next one.
    rest: vec::IntoIter<Segment<Text>>,
    /// The next segment, or what is left of it; `None` when the rest of the text is kept.
    next: Option<Segment<Text>>,
    /// How many bytes were read.
    position: usize,
}

impl<Text: Inserted> SegmentReader<Text> {
    /// Creates a reader at the start of `segments`.
    fn new(segments: Vec<Segment<Text>>) -> Self {
        let mut rest = segments.into_iter();
        let next = rest.next();
        Self { rest, next, position: 0 }
    }

    /// Goes to the next segment, leaving out what is left of this one.
    fn advance(&mut self) {
        self.next = self.rest.next();
    }

    /// Returns how many bytes the next segment is about: without limit when the rest of the text is kept.
    fn next_length(&self) -> usize {
        self.next.map_or(usize::MAX, Segment::length)
    }

    /// Reads `length` bytes, at most those of the next segment.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::NotCharacterBoundary`] when that ends inside a character of an inserted text.
    fn read(&mut self, length: usize) -> Result<Segment<Text>, TextError> {
        let Some(segment) = self.next else { return Ok(Segment::Keep(length)) };
        self.position = self.position.saturating_add(length);
        let left = segment.length().saturating_sub(length);
        let (part, remaining) = match segment {
            Segment::Keep(_) => (Segment::Keep(length), Segment::Keep(left)),
            Segment::Delete(_) => (Segment::Delete(length), Segment::Delete(left)),
            Segment::Insert(inserted) => {
                let (read, remaining) = inserted.split(length).ok_or_else(|| TextError::NotCharacterBoundary { offset: ByteOffset::new(self.position) })?;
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
fn push<Text: Inserted>(segments: &mut Vec<Segment<Text>>, segment: Segment<Text>) {
    match (segments.last_mut(), segment) {
        (Some(Segment::Keep(last)), Segment::Keep(length)) | (Some(Segment::Delete(last)), Segment::Delete(length)) => *last = last.saturating_add(length),
        _ if segment.length() == 0 => {}
        _ => segments.push(segment),
    }
}

/// Returns `segments` as edits: what is removed and inserted at one place is one edit. `text_of` returns the text that a segment inserts, which begins at
/// the given place of the text after the edits.
fn edits_of<'text, Text: Inserted>(
    segments: Vec<Segment<Text>>,
    text_of: impl Fn(Text, ByteOffset) -> Result<Cow<'text, str>, TextError>,
) -> Result<Vec<TextEdit>, TextError> {
    let mut edits = Vec::new();
    let (mut position, mut position_after) = (0_usize, 0_usize);
    let mut open: Option<TextEdit> = None;
    for segment in segments {
        match segment {
            Segment::Keep(length) => {
                edits.extend(open.take());
                position = position.saturating_add(length);
                position_after = position_after.saturating_add(length);
            }
            Segment::Delete(length) => {
                let edit = open.get_or_insert_with(|| TextEdit::insert(ByteOffset::new(position), String::new()));
                position = position.saturating_add(length);
                edit.range.end = ByteOffset::new(position);
            }
            Segment::Insert(inserted) => {
                let text = text_of(inserted, ByteOffset::new(position_after))?;
                open.get_or_insert_with(|| TextEdit::insert(ByteOffset::new(position), String::new())).text.push_str(&text);
                position_after = position_after.saturating_add(inserted.length());
            }
        }
    }
    edits.extend(open);
    Ok(edits)
}

#[cfg(test)]
#[path = "../tests/unit/edit_composition.rs"]
mod tests;
