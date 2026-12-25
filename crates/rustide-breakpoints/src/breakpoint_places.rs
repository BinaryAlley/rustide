//! Where a breakpoint goes that is set on a line (BREAKPOINT-002, BREAKPOINT-003, BREAKPOINT-016).

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// Returns which of `places`, the ones of `text` at which a program can pause in their order, a breakpoint on `line` belongs to. With a `caret` in one of
/// several statements that begin on the line it is that one, and otherwise the first that begins there. On a line inside a statement that began further up
/// it is that statement, and on a line without code the next one below. It is `None` when there is none.
pub(crate) fn place_on_line(places: &[Range<ByteOffset>], text: &TextSnapshot, line: LineIndex, caret: Option<ByteOffset>) -> Option<Range<ByteOffset>> {
    let (start, end) = (text.line_start(line)?, text.line_end(line)?);
    let begins_here = |place: &&Range<ByteOffset>| place.start >= start && place.start <= end;
    let has_code = text.line_text(line).is_some_and(|said| !said.trim().is_empty());
    let at_caret = caret.and_then(|offset| innermost(places, offset)).filter(begins_here);
    let found = at_caret
        .or_else(|| places.iter().find(begins_here))
        .or_else(|| innermost(places, start).filter(|_| has_code))
        .or_else(|| places.iter().find(|place| place.start > end));
    found.cloned()
}

/// Returns the shortest of `places` that holds `offset`, its end included.
fn innermost(places: &[Range<ByteOffset>], offset: ByteOffset) -> Option<&Range<ByteOffset>> {
    let holding = places.iter().filter(|place| place.start <= offset && offset <= place.end);
    holding.min_by_key(|place| place.end.get().saturating_sub(place.start.get()))
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_places.rs"]
mod tests;
