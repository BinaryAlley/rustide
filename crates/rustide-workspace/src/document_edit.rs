//! The [`DocumentEdit`] type.

use std::{ops::Range, sync::Arc};

use rustide_text::{ByteOffset, ChangedPlace, ChangedPlaces, TextSnapshot};

use crate::SourcePosition;

/// From how many places on the lines and columns of an edit are looked up only when they are asked for, so that making it takes no longer for more of them.
const MANY_PLACES: usize = 256;

/// An edit of a document, as places that were reported or found before it follow it (ERRORLIST-033, FINDFILES-039).
///
/// It can change several places at once, as typing with several carets, Replace All and reading a file again do, and what lies between them moves as the text
/// there does. Following it takes time in proportion to the logarithm of the number of its places, and reads no more of the text than its index. Clones share
/// the places.
#[derive(Debug, Clone)]
pub struct DocumentEdit {
    /// The places, in order.
    places: EditedPlaces,
}

/// The places of an edit.
#[derive(Debug, Clone)]
enum EditedPlaces {
    /// Few of them, for which no text has to be kept.
    Few(Arc<[EditedPlace]>),
    /// Many of them.
    Many(ManyPlaces),
}

/// The places of an edit as bytes, with the texts in which their lines and columns are looked up.
#[derive(Debug, Clone)]
struct ManyPlaces {
    /// The text before the edit.
    before: TextSnapshot,
    /// The text after it.
    after: TextSnapshot,
    /// The places.
    places: Arc<[ChangedPlace]>,
    /// Whether this is the edit that takes the one of `places` back, whose texts are the other way round then.
    is_opposite: bool,
}

/// A place that an edit has changed. A position without a column is the start of its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedPlace {
    /// The text that was replaced, in the text before the edit.
    pub replaced: Range<SourcePosition>,
    /// What took its place, in the text after the edit.
    pub new: Range<SourcePosition>,
}

impl ManyPlaces {
    /// Returns the text and the bytes of the place at `index` before the edit, or after it when `is_after`.
    fn side(&self, index: usize, is_after: bool) -> Option<(&TextSnapshot, &Range<ByteOffset>)> {
        let place = self.places.get(index)?;
        Some(if is_after == self.is_opposite { (&self.before, &place.old) } else { (&self.after, &place.new) })
    }

    /// Returns how many places come before the first one whose replaced bytes are not passed at `position`, as `is_passed` says of them and the byte there.
    /// Bytes are compared, so that only the position is looked up in the text and not one of each place that is looked at.
    fn count_while(&self, position: SourcePosition, is_passed: impl Fn(&Range<ByteOffset>, ByteOffset) -> bool) -> usize {
        let text = if self.is_opposite { &self.after } else { &self.before };
        let offset = position.offset_in(text).unwrap_or_else(|| text.length());
        self.places.partition_point(|place| is_passed(if self.is_opposite { &place.new } else { &place.old }, offset))
    }
}

impl DocumentEdit {
    /// Creates the edit that made `after` out of `before` by `changes`. However long the text and its lines are, this takes no longer.
    pub fn new(before: &TextSnapshot, after: &TextSnapshot, changes: impl Into<ChangedPlaces>) -> Self {
        let places = changes.into().places;
        if places.len() >= MANY_PLACES {
            return Self { places: EditedPlaces::Many(ManyPlaces { before: before.clone(), after: after.clone(), places, is_opposite: false }) };
        }
        let positions = |range: &Range<ByteOffset>, text| SourcePosition::of(range.start, text)..SourcePosition::of(range.end, text);
        places.iter().map(|place| EditedPlace { replaced: positions(&place.old, before), new: positions(&place.new, after) }).collect()
    }

    /// Creates the edit that puts text which ends at `new_end` in the place of `replaced`.
    pub fn replacing(replaced: Range<SourcePosition>, new_end: SourcePosition) -> Self {
        let new = replaced.start..new_end;
        [EditedPlace { replaced, new }].into_iter().collect()
    }

    /// Returns the edit that takes this one back.
    #[must_use]
    pub fn opposite(&self) -> Self {
        match &self.places {
            EditedPlaces::Few(places) => places.iter().map(|place| EditedPlace { replaced: place.new.clone(), new: place.replaced.clone() }).collect(),
            EditedPlaces::Many(many) => Self { places: EditedPlaces::Many(ManyPlaces { is_opposite: !many.is_opposite, ..many.clone() }) },
        }
    }

    /// Returns the same edit where `moved` puts each of its positions, because the text before all of its places has changed.
    #[must_use]
    pub fn moved(&self, moved: impl Fn(SourcePosition) -> SourcePosition) -> Self {
        let both = |range: &Range<SourcePosition>| moved(range.start)..moved(range.end);
        self.places().map(|place| EditedPlace { replaced: both(&place.replaced), new: both(&place.new) }).collect()
    }

    /// Returns where the first place starts, or `None` when the edit changes nothing.
    pub fn start(&self) -> Option<SourcePosition> {
        self.place(0).map(|place| place.replaced.start)
    }

    /// Returns the place in whose replaced text the code at `position` is, so that it is gone afterwards, as if the edit had changed nothing else.
    pub fn place_deleting(&self, position: SourcePosition) -> Option<EditedPlace> {
        self.place_before(position).filter(|place| place_of(position) < place_of(place.replaced.end)).map(EditedPlace::alone)
    }

    /// Returns where the code at `position` is after the edit: code behind a place moves with it, and code that was deleted leaves its place where it was.
    ///
    /// A place whose text ends before it starts moves nothing.
    pub fn map(&self, position: SourcePosition) -> SourcePosition {
        self.place_before(position).map_or(position, |place| place.map(position))
    }

    /// Returns what the edit does to `range`, as places to follow one after the other, each as if it were the only one: first those that touch the range, from
    /// the last to the first, and then all before it as one.
    ///
    /// Whoever follows them gives the start of `range` its column first. Without one, it moves to the start of the line above when the line break between them
    /// goes, among places that are not returned by themselves.
    pub fn places_around(&self, range: &Range<SourcePosition>) -> impl Iterator<Item = EditedPlace> {
        let first = self.count_ending_before(range.start);
        let behind = self.count_starting_up_to(range.end);
        let before = first.checked_sub(1).and_then(|last| self.place(last)).zip(self.start());
        let as_one = before.map(|(last, start)| EditedPlace { replaced: start..last.replaced.end, new: start..last.new.end });
        (first..behind).rev().filter_map(|index| self.place(index)).map(EditedPlace::alone).chain(as_one)
    }

    /// Returns the last place that starts at `position` or before it.
    fn place_before(&self, position: SourcePosition) -> Option<EditedPlace> {
        self.place(self.count_starting_up_to(position).checked_sub(1)?)
    }

    /// Returns how many places there are.
    fn count(&self) -> usize {
        match &self.places {
            EditedPlaces::Few(places) => places.len(),
            EditedPlaces::Many(many) => many.places.len(),
        }
    }

    /// Returns the place at `index`.
    fn place(&self, index: usize) -> Option<EditedPlace> {
        match &self.places {
            EditedPlaces::Few(places) => places.get(index).cloned(),
            EditedPlaces::Many(many) => {
                let positions = |is_after| {
                    let (text, bytes) = many.side(index, is_after)?;
                    Some(SourcePosition::of(bytes.start, text)..SourcePosition::of(bytes.end, text))
                };
                Some(EditedPlace { replaced: positions(false)?, new: positions(true)? })
            }
        }
    }

    /// Returns all places, in order.
    pub fn places(&self) -> impl Iterator<Item = EditedPlace> {
        (0..self.count()).filter_map(|index| self.place(index))
    }

    /// Returns how many places start at `position` or before it.
    fn count_starting_up_to(&self, position: SourcePosition) -> usize {
        match &self.places {
            EditedPlaces::Few(places) => places.partition_point(|place| place_of(place.replaced.start) <= place_of(position)),
            EditedPlaces::Many(many) => many.count_while(position, |replaced, offset| replaced.start <= offset),
        }
    }

    /// Returns how many places end before `position`.
    fn count_ending_before(&self, position: SourcePosition) -> usize {
        match &self.places {
            EditedPlaces::Few(places) => places.partition_point(|place| place_of(place.replaced.end) < place_of(position)),
            EditedPlaces::Many(many) => many.count_while(position, |replaced, offset| replaced.end < offset),
        }
    }
}

impl Eq for DocumentEdit {}

impl FromIterator<EditedPlace> for DocumentEdit {
    /// Creates the edit that changes `places`, which are in order.
    fn from_iter<Places: IntoIterator<Item = EditedPlace>>(places: Places) -> Self {
        Self { places: EditedPlaces::Few(places.into_iter().collect()) }
    }
}

impl PartialEq for DocumentEdit {
    fn eq(&self, other: &Self) -> bool {
        self.count() == other.count() && self.places().eq(other.places())
    }
}

impl EditedPlace {
    /// Returns where the code at `position` is after this place was changed: as it is before the place, and otherwise as [`DocumentEdit::map`] says.
    pub fn map(&self, position: SourcePosition) -> SourcePosition {
        let (Range { start, end }, new) = (self.replaced.clone(), &self.new);
        let (_, column) = place_of(position);
        if place_of(start) > place_of(end) || place_of(position) < place_of(start) {
            return position;
        }
        let (line, new_column) = if place_of(position) < place_of(end) {
            place_of(new.start)
        } else if position.line == end.line {
            let (new_line, new_end) = place_of(new.end);
            (new_line, new_end.saturating_add(column.saturating_sub(place_of(end).1)))
        } else {
            (position.line.saturating_sub(end.line).saturating_add(new.end.line), column)
        };
        SourcePosition { line, column: position.column.map(|_| new_column) }
    }

    /// Returns the place as it is when nothing before it has changed.
    fn alone(self) -> Self {
        let ((line, column), (new_line, new_column)) = (place_of(self.replaced.start), place_of(self.new.start));
        if (line, column) == (new_line, new_column) {
            return self;
        }
        let (end_line, end_column) = place_of(self.new.end);
        let end_column = if end_line == new_line { column.saturating_add(end_column.saturating_sub(new_column)) } else { end_column };
        let end = SourcePosition { line: line.saturating_add(end_line.saturating_sub(new_line)), column: Some(end_column) };
        Self { new: self.replaced.start..end, ..self }
    }
}

/// Returns the line and the column of `position`, by which places are compared. Without a column it is the start of the line.
pub(crate) fn place_of(position: SourcePosition) -> (u32, u32) {
    (position.line, position.column.unwrap_or(1).max(1))
}

#[cfg(test)]
#[path = "../tests/unit/document_edit.rs"]
mod tests;
