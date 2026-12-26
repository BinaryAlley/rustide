//! The [`SideMapping`] type.

use std::{ops::Range, sync::Arc};

use crate::{ByteOffset, LineIndex, TextBuffer, TextSnapshot};

/// How one text of a comparison has changed since it was compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SideMapping {
    /// The text as it is now.
    snapshot: TextSnapshot,
    /// Every place that changed, in order.
    replacements: Arc<[Replacement]>,
}

impl SideMapping {
    /// Creates the mapping for a text that is still the compared one.
    pub(crate) fn unchanged(snapshot: TextSnapshot) -> Self {
        Self { snapshot, replacements: Arc::default() }
    }

    /// Creates the mapping from `compared` to the current text of `buffer`, or returns `None` when the buffer does not know how the one became the other.
    pub(crate) fn try_new(compared: &TextSnapshot, buffer: &TextBuffer) -> Option<Self> {
        let edits = buffer.edits_since(compared.version()).ok()?;
        let snapshot = buffer.snapshot();
        let (mut old_end, mut new_end) = (0, 0);
        let mut replacements = Vec::with_capacity(edits.len());
        for edit in &edits {
            let new_start = new_end + edit.range.start.get().checked_sub(old_end)?;
            (old_end, new_end) = (edit.range.end.get(), new_start + edit.text.len());
            replacements.push(Replacement { old: edit.range.start.get()..old_end, new: new_start..new_end });
        }
        let is_complete = compared.length().get().checked_sub(old_end).is_some_and(|rest| new_end + rest == snapshot.length().get());
        is_complete.then(|| Self { snapshot, replacements: replacements.into() })
    }

    /// Returns the text as it is now.
    pub(crate) const fn snapshot(&self) -> &TextSnapshot {
        &self.snapshot
    }

    /// Returns where the bytes `range` of the compared text are now, with all that was put at either end of them.
    pub(crate) fn to_current(&self, range: &Range<usize>) -> Range<usize> {
        moved(range, &self.replacements, |replacement| (&replacement.old, &replacement.new))
    }

    /// Returns where the bytes `range` of the current text were in the compared one, with all that was replaced at either end of them.
    pub(crate) fn to_compared(&self, range: &Range<usize>) -> Range<usize> {
        moved(range, &self.replacements, |replacement| (&replacement.new, &replacement.old))
    }

    /// Returns the lines that went and came since the text was `compared`, in order. A line that was only edited is neither, and of several that became others
    /// the first counts as edited.
    pub(crate) fn line_splices(&self, compared: &TextSnapshot) -> Vec<LineSplice> {
        let splices = self.replacements.iter().map(|replacement| replacement.line_splice(compared, &self.snapshot));
        splices.filter(|splice| !splice.lines.is_empty() || splice.added_count > 0).collect()
    }
}

/// Lines of the compared text that went, and how many came in their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineSplice {
    /// The lines that went. When there are none, both ends are the line before which others came.
    pub(crate) lines: Range<usize>,
    /// How many came.
    pub(crate) added_count: usize,
}

/// A place that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Replacement {
    /// Its bytes in the compared text.
    old: Range<usize>,
    /// Its bytes in the current text.
    new: Range<usize>,
}

impl Replacement {
    /// Returns the lines that this replacement of a part of `compared` takes away and adds in `current`.
    fn line_splice(&self, compared: &TextSnapshot, current: &TextSnapshot) -> LineSplice {
        // A line break of two characters is never cut in two: what is left of it counts as changed as well.
        let before = |text: &TextSnapshot, offset: usize| text.character_before(ByteOffset::new(offset));
        let has_break_before = before(compared, self.old.start) == Some('\r');
        let is_break_after = compared.character_after(ByteOffset::new(self.old.end)) == Some('\n')
            && (before(compared, self.old.end) == Some('\r') || before(current, self.new.end) == Some('\r'));
        let (back, forth) = (usize::from(has_break_before), usize::from(is_break_after));
        let old = EndLines::new(compared, self.old.start - back..self.old.end + forth);
        let new = EndLines::new(current, self.new.start - back..self.new.end + forth);
        let (lines, count) = if old.is_end_at_line_start && new.is_end_at_line_start {
            // The line behind is whole.
            (old.first..old.last, new.last - new.first)
        } else if old.is_start_at_line_end && new.is_start_at_line_end {
            // The line before is whole.
            (old.first + 1..old.last + 1, new.last - new.first)
        } else {
            (old.first..old.last + 1, new.last - new.first + 1)
        };
        let edited = usize::from(!lines.is_empty() && count > 0);
        LineSplice { lines: lines.start + edited..lines.end, added_count: count - edited }
    }
}

/// The lines that the ends of a range are in.
struct EndLines {
    /// The line of the start.
    first: usize,
    /// The line of the end.
    last: usize,
    /// Whether the range starts where its first line ends.
    is_start_at_line_end: bool,
    /// Whether the range ends where its last line starts.
    is_end_at_line_start: bool,
}

impl EndLines {
    /// Finds the lines of the bytes `range` of `text`.
    fn new(text: &TextSnapshot, range: Range<usize>) -> Self {
        let (start, end) = (ByteOffset::new(range.start), ByteOffset::new(range.end));
        let (first, last): (LineIndex, LineIndex) = (text.line_of(start), text.line_of(end));
        Self {
            first: first.get(),
            last: last.get(),
            is_start_at_line_end: text.line_end(first) == Some(start),
            is_end_at_line_start: text.line_start(last) == Some(end),
        }
    }
}

/// Returns where `range` is after `replacements`, of which `ends` gives the bytes before and after. An end inside a replaced place, or at one, moves to the far
/// side of what is there now.
fn moved(range: &Range<usize>, replacements: &[Replacement], ends: impl Fn(&Replacement) -> (&Range<usize>, &Range<usize>)) -> Range<usize> {
    let last_before = |offset: usize| {
        let count = replacements.partition_point(|replacement| ends(replacement).0.start <= offset);
        count.checked_sub(1).and_then(|index| replacements.get(index)).map(&ends)
    };
    let start = last_before(range.start)
        .map_or(range.start, |(from, to)| if range.start < from.end || range.start == from.start { to.start } else { to.end + (range.start - from.end) });
    let end = last_before(range.end).map_or(range.end, |(from, to)| if range.end <= from.end { to.end } else { to.end + (range.end - from.end) });
    start..end.max(start)
}
