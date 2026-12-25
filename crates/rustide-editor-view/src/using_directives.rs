//! Where a `using` directive goes among those that were put in at the same place since its edits were asked for (COMPLETION-185).

use std::ops::Range;

use rustide_text::{ByteOffset, TextEdit, TextSnapshot};

/// The keyword that starts a directive, with the blank behind it.
const KEYWORD: &str = "using ";

/// What becomes of a directive that others were put in beside.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PlacedDirective {
    /// The edit that puts it in, or `None` when it is there already.
    pub(crate) edit: Option<TextEdit>,
}

/// Returns where `text`, which was to be put in where `since` is now, goes when it is one directive and `since` was put in there as directives too: in the
/// language's order, `System` first, without the empty line that is there already. Returns `None` for anything else, such as an alias.
///
/// The language may give the directive `using A;` before `using B;` as `A;`, a line break and `using ` behind the `using ` that is there.
pub(crate) fn place_among_directives(snapshot: &TextSnapshot, since: Range<ByteOffset>, text: &str) -> Option<PlacedDirective> {
    if since.is_empty() {
        return None;
    }
    let line_start = snapshot.line_start(snapshot.line_of(since.start))?;
    let lead = snapshot.text_in(line_start..since.start).ok()?.into_owned();
    if !lead.is_empty() && lead != KEYWORD {
        return None;
    }
    let there = format!("{lead}{}", snapshot.text_in(since).ok()?);
    let added = format!("{lead}{text}");
    let mut added_lines = added.strip_suffix(&lead)?.split_inclusive('\n').filter(|line| !line.trim().is_empty());
    let (line, None) = (added_lines.next()?, added_lines.next()) else { return None };
    let key = sort_key(line)?;
    let mut place = line_start.get();
    let mut end_of_last = None;
    let mut before_next = None;
    for present in there.strip_suffix(&lead)?.split_inclusive('\n') {
        if !present.trim().is_empty() {
            let present_key = sort_key(present)?;
            if present.trim() == line.trim() {
                return Some(PlacedDirective { edit: None });
            }
            if before_next.is_none() && key < present_key {
                before_next = Some(place);
            }
            end_of_last = Some(place.saturating_add(present.len()));
        }
        place = place.saturating_add(present.len());
    }
    let sorted_place = before_next.or(end_of_last)?;
    Some(PlacedDirective { edit: Some(TextEdit::insert(ByteOffset::new(sorted_place), line)) })
}

/// Returns what the directive `line`, with its line break, is sorted by: whether it is not in `System`, and the parts of its name whatever their case. Returns
/// `None` when it is not a whole line that only imports a namespace.
fn sort_key(line: &str) -> Option<(bool, Vec<String>)> {
    let name = line.strip_suffix('\n')?.trim_end().strip_prefix(KEYWORD)?.strip_suffix(';')?;
    let parts: Vec<String> = name.split('.').map(str::to_lowercase).collect();
    let is_name = parts.iter().all(|part| !part.is_empty() && part.chars().all(|character| character.is_alphanumeric() || character == '_'));
    let is_outside_system = parts.first().is_none_or(|first| first != "system");
    is_name.then_some((is_outside_system, parts))
}

#[cfg(test)]
#[path = "../tests/unit/using_directives.rs"]
mod tests;
