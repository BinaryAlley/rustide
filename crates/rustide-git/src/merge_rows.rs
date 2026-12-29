//! The [`MergeRows`] type: how the three texts of a merge are laid out so that lines that belong together are level (MERGEEDITOR-026, MERGEEDITOR-054).

use std::ops::Range;

use rustide_editor::RowRooms;
use rustide_text::{LineIndex, MergeBlock, MergeSide, TextSnapshot};

use crate::{MergeResult, TakenSides, merge_part::MergePart};

/// Where a stretch of lines is in one of the texts, with the room that keeps it level with the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlacedLines {
    /// Its lines, of which there can be none.
    pub(crate) lines: Range<LineIndex>,
    /// How many rows of the room above its first line belong to what is above it.
    pub(crate) before: usize,
    /// How many rows of room it has above its lines.
    pub(crate) above: usize,
    /// How many rows of room it has below its lines.
    pub(crate) below: usize,
}

/// A stretch of lines in all three texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LevelLines {
    /// Where it is in the incoming text.
    incoming: PlacedLines,
    /// Where it is in the result.
    result: PlacedLines,
    /// Where it is in the current text.
    current: PlacedLines,
}

impl LevelLines {
    /// Returns where it is in the text of `part`.
    pub(crate) const fn part(&self, part: MergePart) -> &PlacedLines {
        match part {
            MergePart::Incoming => &self.incoming,
            MergePart::Result => &self.result,
            MergePart::Current => &self.current,
        }
    }
}

/// The blocks and the lines written by hand, level in all three texts, which are equally high therefore. It is made anew when lines come or go, by looking at
/// each block once without reading any text. While somebody types within a line it stays as it is.
#[derive(Debug, Clone, Default)]
pub(crate) struct MergeRows {
    /// The blocks, as the merge has them.
    blocks: Vec<LevelLines>,
    /// The lines written by hand outside of the blocks, in order.
    written: Vec<LevelLines>,
    /// The room in the incoming text.
    incoming: RowRooms,
    /// The room in the result.
    result: RowRooms,
    /// The room in the current text.
    current: RowRooms,
}

impl MergeRows {
    /// Works out the rows of `result`, whose text is `text`.
    pub(crate) fn new(result: &MergeResult, text: &TextSnapshot) -> Self {
        let mut building = [RoomList::default(), RoomList::default(), RoomList::default()];
        let count = result.merge().blocks().len();
        let mut rows = Self { blocks: Vec::with_capacity(count), ..Self::default() };
        for index in 0..=count {
            if let Some(written) = written_lines(result, index, text) {
                rows.written.push(place(&mut building, written));
            }
            let Some((block, state)) = result.merge().blocks().get(index).zip(result.state(index)) else { continue };
            rows.blocks.push(place(&mut building, block_lines(block, state.taken, result.lines(index, text))));
        }
        let [incoming, in_result, current] = building.map(|list| RowRooms::new(list.rooms));
        Self { incoming, result: in_result, current, ..rows }
    }

    /// Returns the room in the text of `part`.
    pub(crate) const fn rooms(&self, part: MergePart) -> &RowRooms {
        match part {
            MergePart::Incoming => &self.incoming,
            MergePart::Result => &self.result,
            MergePart::Current => &self.current,
        }
    }

    /// Returns those blocks that have lines or room among `lines` of `part`, each with its number from 0.
    pub(crate) fn blocks_in(&self, part: MergePart, lines: &Range<LineIndex>) -> impl Iterator<Item = (usize, &PlacedLines)> {
        let shown = range_in(&self.blocks, part, lines);
        shown.clone().zip(self.blocks.get(shown).unwrap_or_default()).map(move |(index, block)| (index, block.part(part)))
    }

    /// Returns those stretches of lines written by hand that have lines or room among `lines` of `part`.
    pub(crate) fn written_in(&self, part: MergePart, lines: &Range<LineIndex>) -> impl Iterator<Item = &PlacedLines> {
        self.written.get(range_in(&self.written, part, lines)).unwrap_or_default().iter().map(move |written| written.part(part))
    }
}

/// The lines of a stretch in a text, with the room above and below them.
type LinesWithRoom = (Range<LineIndex>, usize, usize);

/// The room of a text while it is worked out.
#[derive(Debug, Default)]
struct RoomList {
    /// The line that each room stands above and how high it is, in order.
    rooms: Vec<(LineIndex, usize)>,
}

impl RoomList {
    /// Adds the room of the lines `lines` below all that is there.
    fn place(&mut self, (lines, above, below): LinesWithRoom) -> PlacedLines {
        let before = self.rooms.last().filter(|(line, _)| *line == lines.start).map_or(0, |(_, rows)| *rows);
        self.add(lines.start, above);
        self.add(lines.end, below);
        PlacedLines { lines, before, above, below }
    }

    /// Adds `rows` above `line`.
    fn add(&mut self, line: LineIndex, rows: usize) {
        match self.rooms.last_mut().filter(|(last, _)| *last == line) {
            Some((_, known)) => *known = known.saturating_add(rows),
            None if rows > 0 => self.rooms.push((line, rows)),
            None => {}
        }
    }
}

/// Places `lines` of the incoming text, the result and the current text.
fn place(building: &mut [RoomList; 3], lines: [LinesWithRoom; 3]) -> LevelLines {
    let [in_incoming, in_result, in_current] = building;
    let [incoming, result, current] = lines;
    LevelLines { incoming: in_incoming.place(incoming), result: in_result.place(result), current: in_current.place(current) }
}

/// Returns how many lines `lines` are.
const fn count_of(lines: &Range<LineIndex>) -> usize {
    lines.end.get().saturating_sub(lines.start.get())
}

/// Returns the lines of `block`, of which `taken` is taken and which has `in_result` of the result, with the room that makes them equally high. A text that
/// lacks lines has the room above its own, but when both sides are taken each side is beside its own lines in the result.
fn block_lines(block: &MergeBlock, taken: TakenSides, in_result: Range<LineIndex>) -> [LinesWithRoom; 3] {
    let [incoming, current] = [MergeSide::Incoming, MergeSide::Current].map(|side| block.lines(side).clone());
    let height = count_of(&incoming).max(count_of(&current)).max(count_of(&in_result));
    let side = |lines: Range<LineIndex>, side: MergeSide| {
        let missing = height.saturating_sub(count_of(&lines));
        let above = match taken {
            TakenSides::Nothing | TakenSides::One(_) => missing,
            TakenSides::BothFrom(first) if first == side => 0,
            TakenSides::BothFrom(first) => missing.min(count_of(block.lines(first))),
        };
        (lines, above, missing.saturating_sub(above))
    };
    let missing = height.saturating_sub(count_of(&in_result));
    [side(incoming, MergeSide::Incoming), (in_result, missing, 0), side(current, MergeSide::Current)]
}

/// Returns the lines that were written by hand in the unchanged ones above the block `index` of `result`, or below the last one, with the unchanged lines whose
/// place they have in the upper texts and the room that keeps all level (MERGEEDITOR-042). `None` when nothing was written there.
fn written_lines(result: &MergeResult, index: usize, text: &TextSnapshot) -> Option<[LinesWithRoom; 3]> {
    let written = result.edited_above(index)?;
    let (start, end) = (text.line_of(written.start), text.line_of(written.end));
    let is_line_start = |line: LineIndex, offset| text.line_start(line) == Some(offset);
    let first = if !is_line_start(start, written.start) && text.line_end(start) == Some(written.start) { start.get().saturating_add(1) } else { start.get() };
    let last = if is_line_start(end, written.end) { end.get() } else { end.get().saturating_add(1) };
    // Where only the rest of a line was removed, up to the end of another one, no line is new.
    let is_empty = written.start == written.end && first > start.get();
    let lines = first..if is_empty { first } else { last.max(first) };
    let blocks = result.merge().blocks();
    let above = index.checked_sub(1);
    let stretch_start = above.map_or(0, |known| result.lines(known, text).end.get());
    let stretch_end = if index < blocks.len() { result.lines(index, text).start.get() } else { text.line_count() };
    let (kept_above, kept_below) = (lines.start.saturating_sub(stretch_start), stretch_end.saturating_sub(lines.end));
    let in_side = |side: MergeSide| {
        let from = above.and_then(|known| blocks.get(known)).map_or(0, |block| block.lines(side).end.get());
        let to = blocks.get(index).map_or_else(|| result.merge().text(side).line_count(), |block| block.lines(side).start.get());
        let first_replaced = from.saturating_add(kept_above).min(to);
        first_replaced..to.saturating_sub(kept_below).max(first_replaced)
    };
    let [incoming, current] = [MergeSide::Incoming, MergeSide::Current].map(in_side);
    let height = lines.len().max(incoming.len()).max(current.len());
    let with_room = |found: Range<usize>| (LineIndex::new(found.start)..LineIndex::new(found.end), 0, height.saturating_sub(found.len()));
    (height > 0).then(|| [with_room(incoming), with_room(lines), with_room(current)])
}

/// Returns which of `stretches`, which are in order, have lines or room among `lines` of `part`. The room above a line is among it.
fn range_in(stretches: &[LevelLines], part: MergePart, lines: &Range<LineIndex>) -> Range<usize> {
    let first = stretches.partition_point(|stretch| stretch.part(part).lines.end < lines.start);
    first..stretches.partition_point(|stretch| stretch.part(part).lines.start <= lines.end).max(first)
}

#[cfg(test)]
#[path = "../tests/unit/merge_rows.rs"]
mod tests;
