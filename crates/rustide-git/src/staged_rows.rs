//! The [`StagedRows`] type: the staged text read as rows of a comparison of which some were staged before (COMPARE-083, COMPARE-086).

use std::{borrow::Cow, ops::Range, sync::atomic::AtomicBool};

use rustide_text::{ComparedSide, TextComparison, WhiteSpaceAtEnds};

use crate::{IndexPart, index_part::count_of};

/// The most places that are followed at a time. Only a difference with very many equal lines has more, and then the right one is not certain.
const MAXIMUM_PLACES: usize = 256;

/// A row of the comparison: the line that it has before it is taken over, and the one after that. A line that does not differ is both.
#[derive(Debug, Clone, Copy)]
struct Row<'text> {
    /// The line of the text that lines are put into.
    seen: Option<&'text str>,
    /// The line of the text that they are from.
    source: Option<&'text str>,
}

/// The rows of a comparison, and which of them a part takes over.
#[derive(Debug)]
struct StagedRows<'text> {
    /// All rows of both texts.
    rows: Vec<Row<'text>>,
    /// The rows of the part.
    part: Range<usize>,
}

impl<'text> StagedRows<'text> {
    /// Reads the rows of `comparison`, whose text on `into` is `seen` and whose other one is `source`. Returns `None` when `part` is in none of its
    /// differences.
    fn new(comparison: &TextComparison, into: ComparedSide, part: &IndexPart, [seen, source]: [&'text [Cow<'text, str>]; 2]) -> Option<Self> {
        let line = |lines: &'text [Cow<'text, str>], number: usize| lines.get(number).map(AsRef::as_ref);
        let same = |number: usize| Row { seen: line(seen, number), source: line(seen, number) };
        let (mut rows, mut next, mut wanted) = (Vec::with_capacity(seen.len()), 0, None);
        for difference in (0..comparison.difference_count()).filter_map(|index| comparison.difference(index)) {
            let (goes, comes) = match into {
                ComparedSide::Left => (difference.left_lines, difference.right_lines),
                ComparedSide::Right => (difference.right_lines, difference.left_lines),
            };
            let (gone, come) = (goes.start.get()..goes.end.get(), comes.start.get()..comes.end.get());
            rows.extend((next..gone.start).map(same));
            if comes == part.around && goes.start <= part.replaced.start && part.replaced.end <= goes.end {
                let above = if part.taken.is_empty() {
                    part.replaced.start.get().saturating_sub(gone.start)
                } else {
                    part.taken.start.get().saturating_sub(come.start)
                };
                let first = rows.len().saturating_add(above);
                wanted = Some(first..first.saturating_add(count_of(&part.replaced).max(count_of(&part.taken))));
            }
            rows.extend((0..gone.len().max(come.len())).map(|row| Row {
                seen: gone.clone().nth(row).and_then(|number| line(seen, number)),
                source: come.clone().nth(row).and_then(|number| line(source, number)),
            }));
            next = gone.end;
        }
        rows.extend((next..seen.len()).map(same));
        wanted.map(|wanted_rows| Self { rows, part: wanted_rows })
    }

    /// Returns every range of `now`, the staged lines, that can be the rows of the part when each row of the comparison is there either as it was or taken
    /// over. Returns `None` when there are too many.
    fn places_in(&self, now: &[Cow<'_, str>]) -> Option<Vec<Range<usize>>> {
        let down = |places: Vec<usize>, row: &Row<'_>| {
            next_places(&places, *row, |place, line| now.get(place).is_some_and(|known| known == line).then(|| place.saturating_add(1)))
        };
        let up = |places: Vec<usize>, row: &Row<'_>| {
            next_places(&places, *row, |place, line| place.checked_sub(1).filter(|above| now.get(*above).is_some_and(|known| known == line)))
        };
        let (above, rest) = self.rows.split_at_checked(self.part.start)?;
        let (own, below) = rest.split_at_checked(self.part.len())?;
        let starts = above.iter().try_fold(vec![0], down)?;
        let ends = below.iter().rev().try_fold(vec![now.len()], up)?;
        let mut found = Vec::new();
        for start in starts {
            let reached = own.iter().try_fold(vec![start], down)?;
            found.extend(reached.into_iter().filter(|end| ends.contains(end)).map(|end| start..end));
        }
        Some(found)
    }
}

/// Returns every range of `now`, the staged lines, that can be the place of `part` when the staged text has nothing but rows of the comparison, each as it was
/// or taken over. Returns `None` when there are too many to look at, and none when the staged text has other lines.
pub(crate) fn places_of(part: &IndexPart, [seen, source]: [&[Cow<'_, str>]; 2], now: &[Cow<'_, str>]) -> Option<Vec<Range<usize>>> {
    // Which of both texts was at the left is not known any more, and equal lines can be matched otherwise the other way round. So both are looked at.
    for white_space in [WhiteSpaceAtEnds::Counted, WhiteSpaceAtEnds::Ignored] {
        let mut found: Option<Vec<Range<usize>>> = None;
        for into in [ComparedSide::Left, ComparedSide::Right] {
            let [left, right] = if into == ComparedSide::Left { [&part.seen, &part.source] } else { [&part.source, &part.seen] };
            let Some(comparison) = TextComparison::try_new(left, right, white_space, &AtomicBool::new(false)) else { continue };
            if let Some(rows) = StagedRows::new(&comparison, into, part, [seen, source]) {
                found.get_or_insert_default().extend(rows.places_in(now)?);
            }
        }
        if found.is_some() {
            return found;
        }
    }
    Some(Vec::new())
}

/// Returns where `places` lead over `row`, with either of its lines or without one. `step` returns the place behind a line, if it is there. Returns `None` when
/// there are more than [`MAXIMUM_PLACES`].
fn next_places(places: &[usize], row: Row<'_>, step: impl Fn(usize, &str) -> Option<usize>) -> Option<Vec<usize>> {
    let behind = |place: usize| [row.seen, row.source].map(|line| line.map_or(Some(place), |text| step(place, text)));
    let mut next: Vec<usize> = places.iter().flat_map(|place| behind(*place)).flatten().collect();
    next.sort_unstable();
    next.dedup();
    (next.len() <= MAXIMUM_PLACES).then_some(next)
}
