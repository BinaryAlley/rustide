//! The [`SearchedParts`] type.

use std::{fmt, ops::Range, str::FromStr, sync::Arc};

use rustide_text::{Bias, ByteOffset, TextEdit};

/// The parts of a text that a search is limited to, such as what is selected: they are in order, none is empty, and none lies over another.
///
/// Such a search still looks at the whole text. So a match is the same as without a limit, `^` and `$` stay the ends of lines, and only matches that are wholly
/// inside one part count.
///
/// As a text, such as in the argument of a command, they are their first and last places in bytes: `7-27,30-35`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchedParts(Arc<[Range<ByteOffset>]>);

impl SearchedParts {
    /// Creates the parts at `ranges`, which can be in any order. Empty ones are left out, and those that lie over each other or touch become one.
    pub fn new(ranges: impl IntoIterator<Item = Range<ByteOffset>>) -> Self {
        let mut sorted: Vec<Range<ByteOffset>> = ranges.into_iter().filter(|range| range.start < range.end).collect();
        sorted.sort_unstable_by_key(|range| range.start);
        let mut parts: Vec<Range<ByteOffset>> = Vec::with_capacity(sorted.len());
        for range in sorted {
            match parts.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                Some(_) | None => parts.push(range),
            }
        }
        Self(parts.into())
    }

    /// Returns whether there are none, so that nothing can be found.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns where the parts are.
    pub const fn ranges(&self) -> &Arc<[Range<ByteOffset>]> {
        &self.0
    }

    /// Returns the range from the start of the first part to the end of the last one, or `None` when there are none.
    pub fn extent(&self) -> Option<Range<ByteOffset>> {
        Some(self.0.first()?.start..self.0.last()?.end)
    }

    /// Returns whether `place` is wholly inside one part.
    pub fn contains(&self, place: &Range<ByteOffset>) -> bool {
        let index = self.0.partition_point(|part| part.end < place.end);
        self.0.get(index).is_some_and(|part| part.start <= place.start && place.end <= part.end)
    }

    /// Returns where the parts are after edits, when `map` says where each place of the text before them is now. What was put in inside a part belongs to it,
    /// what was put in right at its edge does not, and what took the place of text at its edge does. A part whose whole text is gone is gone too.
    ///
    /// It returns `None` when `map` does not know a place.
    #[must_use]
    pub fn moved(&self, map: impl Fn(ByteOffset, Bias) -> Option<ByteOffset>) -> Option<Self> {
        let parts = self.0.iter().map(|part| Some(moved_start(part.start, &map)?..map(part.end, Bias::Left)?));
        parts.collect::<Option<Vec<_>>>().map(Self::new)
    }

    /// Returns where the parts are after `edits`, which were made inside them: the new texts belong to them, also at their edges. The places of the edits are
    /// in the text before all of them, and in order.
    #[must_use]
    pub fn after_edits(&self, edits: &[TextEdit]) -> Self {
        let mut remaining = edits.iter().peekable();
        let (mut removed, mut inserted) = (0_usize, 0_usize);
        let mut parts = Vec::with_capacity(self.0.len());
        for part in self.0.iter() {
            let mut take_edits_while = |is_before: &dyn Fn(&TextEdit) -> bool| {
                while let Some(edit) = remaining.next_if(|edit| is_before(edit)) {
                    removed = removed.saturating_add(edit.range.end.get().saturating_sub(edit.range.start.get()));
                    inserted = inserted.saturating_add(edit.text.len());
                }
                (removed, inserted)
            };
            let moved = |place: ByteOffset, (gone, new): (usize, usize)| ByteOffset::new(place.get().saturating_add(new).saturating_sub(gone));
            let start = moved(part.start, take_edits_while(&|edit| edit.range.start < part.start));
            let end = moved(part.end, take_edits_while(&|edit| edit.range.end <= part.end));
            parts.push(start..end);
        }
        Self::new(parts)
    }
}

impl fmt::Display for SearchedParts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, part) in self.0.iter().enumerate() {
            let separator = if index == 0 { "" } else { "," };
            write!(formatter, "{separator}{}-{}", part.start.get(), part.end.get())?;
        }
        Ok(())
    }
}

impl FromStr for SearchedParts {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let offset = |number: &str| number.parse().ok().map(ByteOffset::new);
        let part = |written: &str| {
            let (start, end) = written.split_once('-')?;
            Some(offset(start)?..offset(end)?).filter(|range| range.start < range.end)
        };
        let parts: Option<Vec<_>> = text.split(',').map(part).collect();
        parts.map(Self::new).ok_or_else(|| format!("\"{text}\" names no parts of a text, as 7-27,30-35 does."))
    }
}

/// Returns where a part that began at `start` begins after edits, as `map` says. What was put in right before it stays outside. When the text behind `start`
/// was replaced, the new text belongs to the part. `map` cannot tell one from the other by the place alone, but by that of the byte behind it, which is gone
/// then.
fn moved_start(start: ByteOffset, map: &impl Fn(ByteOffset, Bias) -> Option<ByteOffset>) -> Option<ByteOffset> {
    let (before, behind) = (map(start, Bias::Left)?, map(start, Bias::Right)?);
    let is_replaced = before < behind && map(ByteOffset::new(start.get().saturating_add(1)), Bias::Left)? <= behind;
    Some(if is_replaced { before } else { behind })
}
