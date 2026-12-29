//! The [`DisplayMap`] type.

use std::{
    ops::{Range, RangeInclusive},
    sync::Arc,
};

use rustide_text::{ComparedRow, FoldedLines, LineIndex};

use crate::{ComparedRows, DisplayRow, RowGap, RowPlace, RowRooms, to_count, to_float};

/// Which lines the editor shows as which rows, with the lines of collapsed regions hidden, above which rows a hint stands, and below which row there is a
/// gap. Looking up a row or a line takes time logarithmic in the number of collapsed regions, never proportional to the document.
///
/// Rows are rows of text, all of the same height. A hint is no row: it only moves the rows below it down. How far down something is, is its offset, in
/// heights of a row. The height of a hint in this unit depends on how the text is drawn, so whoever draws it passes it along. Between offsets and rows it
/// takes time logarithmic in the number of hints.
///
/// A gap ([`RowGap`]) is no row either: it is room below a row, some whole rows high, for something that is no text. The hint of the row below it stands
/// between the gap and that row.
///
/// The rows of a text that is compared with another one also have room between them where the other text has more ([`ComparedRows`]). No region is
/// collapsed in such a text (COMPARE-038): only the equal lines that its summary folds are hidden, and which row shows which line is asked there. A gap in one
/// of the two texts is room of the same height in the other one.
///
/// A text that a feature lays out beside others itself has [`RowRooms`]: room above any number of lines. A compared text has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisplayMap {
    /// The number of lines in the text.
    line_count: usize,
    /// The hidden line ranges, in order, not overlapping.
    hidden: Vec<RangeInclusive<usize>>,
    /// For each hidden range, how many lines are hidden up to and including it.
    hidden_through: Vec<usize>,
    /// For each hidden range, the first row after it: rows from here on show lines below it.
    start_rows: Vec<usize>,
    /// The rows that have a hint above them, in order.
    hint_rows: Arc<[DisplayRow]>,
    /// The gap between two rows, if there is one.
    gap: Option<RowGap>,
    /// How the rows are placed beside those of another text, while this one is compared with it.
    compared: Option<ComparedRows>,
    /// The room above lines that a feature has put there.
    rooms: RowRooms,
}

impl DisplayMap {
    /// Creates the map of a text of `line_count` lines with the lines in `hidden` hidden. The ranges may overlap and
    /// come in any order.
    pub fn new(line_count: usize, hidden: impl IntoIterator<Item = RangeInclusive<LineIndex>>) -> Self {
        let mut ranges: Vec<RangeInclusive<usize>> = hidden
            .into_iter()
            .map(|range| range.start().get()..=range.end().get().min(line_count.saturating_sub(1)))
            .filter(|range| !range.is_empty())
            .collect();
        ranges.sort_unstable_by_key(|range| *range.start());
        let mut merged: Vec<RangeInclusive<usize>> = Vec::with_capacity(ranges.len());
        for range in ranges {
            match merged.last_mut() {
                Some(last) if *range.start() <= last.end().saturating_add(1) => *last = *last.start()..=(*last.end()).max(*range.end()),
                _ => merged.push(range),
            }
        }
        let mut hidden_through = Vec::with_capacity(merged.len());
        let mut start_rows = Vec::with_capacity(merged.len());
        let mut total = 0_usize;
        for range in &merged {
            start_rows.push(range.start().saturating_sub(total));
            total = total.saturating_add(range.end().saturating_sub(*range.start()).saturating_add(1));
            hidden_through.push(total);
        }
        Self { line_count, hidden: merged, hidden_through, start_rows, hint_rows: Arc::default(), gap: None, compared: None, rooms: RowRooms::default() }
    }

    /// Returns the map with its rows placed as `compared` says, for a text without hidden lines. The hints and the gap come after that.
    #[must_use]
    pub fn with_compared_rows(mut self, compared: ComparedRows) -> Self {
        self.compared = Some(compared);
        self
    }

    /// Returns how the rows are placed beside those of another text, while this one is compared with it.
    pub const fn compared_rows(&self) -> Option<&ComparedRows> {
        self.compared.as_ref()
    }

    /// Returns the map with a gap of `rows` heights of a row below the row that shows `line`, in place of the one it had. Without rows there is no gap.
    #[must_use]
    pub fn with_gap(mut self, line: LineIndex, rows: usize) -> Self {
        self.gap = (rows > 0).then(|| RowGap { row: self.row_of_line(line), rows });
        self
    }

    /// Returns the gap between two rows, if there is one.
    pub const fn gap(&self) -> Option<RowGap> {
        self.gap
    }

    /// Returns the map with `rooms` above its lines, for a text that is not compared.
    #[must_use]
    pub fn with_rooms(mut self, rooms: RowRooms) -> Self {
        self.rooms = rooms;
        self
    }

    /// Returns the room above lines that a feature has put there.
    pub const fn rooms(&self) -> &RowRooms {
        &self.rooms
    }

    /// Returns the number of lines in the text.
    pub(crate) const fn line_count(&self) -> usize {
        self.line_count
    }

    /// Returns how many heights of a row the room above the text of `row` takes, beside that of the hints: that of the gap, when it stands above that row, that
    /// of the rooms, and of the rows that only the compared text has.
    pub fn gap_rows_above(&self, row: DisplayRow) -> usize {
        let Some(compared) = &self.compared else {
            let of_gap = self.gap.filter(|gap| gap.row < row).map_or(0, |gap| gap.rows);
            return of_gap.saturating_add(self.room_rows_above(row));
        };
        let place = compared.place_of(row);
        place.saturating_sub(row.get()).saturating_add(self.gap_rows_above_place(compared, place))
    }

    /// Returns how high the rooms above the text of `row` are together. Room at the end of the text is above the rows past the end.
    fn room_rows_above(&self, row: DisplayRow) -> usize {
        if self.rooms.is_empty() {
            return 0;
        }
        let is_past_end = row.get() >= self.row_count();
        self.rooms.rows_above(if is_past_end { LineIndex::new(self.line_count) } else { self.line_of_row(row) })
    }

    /// Returns where the text has room for rows that only the compared text has, within `offsets`, with hints that are `hint_height` high: each stretch of such
    /// rows from its top to its bottom, in heights of a row. The time this takes grows with the rows in `offsets` alone.
    pub fn filler_rows(&self, offsets: Range<f32>, hint_height: f32) -> Vec<Range<f32>> {
        let Some(compared) = &self.compared else { return Vec::new() };
        let mut found: Vec<Range<f32>> = Vec::new();
        let mut goes_on = false;
        for place in self.compared_place_at(compared, offsets.start.max(0.0), hint_height).0..compared.row_count() {
            let hints = self.hints_above_place(compared, place);
            let top = to_float(place.saturating_add(self.gap_rows_above_place(compared, place))) + to_float(hints) * hint_height;
            if top >= offsets.end {
                break;
            }
            let is_filler = compared.is_filler(place);
            match found.last_mut().filter(|_| goes_on && is_filler) {
                Some(stretch) => stretch.end = top + 1.0,
                None if is_filler => {
                    let hints_before = place.checked_sub(1).map_or(0, |above| self.hints_above_place(compared, above));
                    found.push(if hints > hints_before { top - hint_height } else { top }..top + 1.0);
                }
                None => {}
            }
            goes_on = is_filler;
        }
        found
    }

    /// Returns the map with a hint above each of `lines` that is not hidden. They come in order; a line that comes twice has one hint.
    #[must_use]
    pub fn with_hints(mut self, lines: impl IntoIterator<Item = LineIndex>) -> Self {
        let mut rows: Vec<DisplayRow> = lines.into_iter().filter(|line| !self.is_hidden(*line)).map(|line| self.row_of_line(line)).collect();
        rows.dedup();
        self.hint_rows = rows.into();
        self
    }

    /// Returns the number of rows shown.
    pub fn row_count(&self) -> usize {
        if let Some(compared) = self.folding() {
            return compared.own_row_count();
        }
        self.line_count.saturating_sub(self.hidden_through.last().copied().unwrap_or_default()).max(1)
    }

    /// Returns those of `rows` that have a hint above them, in order.
    pub fn hint_rows(&self, rows: Range<DisplayRow>) -> &[DisplayRow] {
        let first = self.hint_rows.partition_point(|row| *row < rows.start);
        let end = self.hint_rows.partition_point(|row| *row < rows.end);
        self.hint_rows.get(first..end).unwrap_or_default()
    }

    /// Returns all rows that have a hint above them, in order, for a text that this one is compared with ([`ComparedRows::with_hints_beside`]).
    pub fn all_hint_rows(&self) -> Arc<[DisplayRow]> {
        Arc::clone(&self.hint_rows)
    }

    /// Returns whether `row` has a hint above it.
    pub fn has_hint(&self, row: DisplayRow) -> bool {
        self.hint_rows.binary_search(&row).is_ok()
    }

    /// Returns how many hints stand above the text of `row`, its own one included. Room beside a hint of the compared text counts as one.
    pub fn hints_above(&self, row: DisplayRow) -> usize {
        let beside = self.compared.as_ref().map_or(0, |compared| compared.hints_beside_above(compared.place_of(row)));
        self.hint_rows.partition_point(|hinted| *hinted <= row).saturating_add(beside)
    }

    /// Returns how far down the text of `row` begins, in heights of a row, with hints that are `hint_height` high and the gap. Without hints and a gap,
    /// that is the number of the row. Rows past the end go on below the last one.
    pub fn offset_of_row(&self, row: DisplayRow, hint_height: f32) -> f32 {
        to_float(row.get().saturating_add(self.gap_rows_above(row))) + to_float(self.hints_above(row)) * hint_height
    }

    /// Returns what is `offset` heights of a row down, with hints that are `hint_height` high: the inverse of [`Self::offset_of_row`]. Above the text is the
    /// first row or its hint, and rows past the end go on below the last one. In the gap is the row that it stands below, and in the
    /// room for rows that only the compared text has is the row above that.
    pub fn place_at(&self, offset: f32, hint_height: f32) -> RowPlace {
        let offset = offset.max(0.0);
        if let Some(compared) = &self.compared {
            let (place, is_in_room) = self.compared_place_at(compared, offset, hint_height);
            let row = compared.row_at(place);
            return RowPlace { row, is_in_hint: is_in_room && self.has_hint(row) };
        }
        if !self.rooms.is_empty() {
            return self.place_among_rooms(offset, hint_height);
        }
        let gap_end = self.gap.map(|gap| (gap, self.gap_end(gap, hint_height)));
        if let Some((gap, _)) = gap_end.filter(|(gap, end)| offset >= self.offset_of_row(gap.row, hint_height) + 1.0 && offset < *end) {
            return RowPlace { row: gap.row, is_in_hint: false };
        }
        let hints = self.hints_begun_at(offset, hint_height);
        let last_hinted = hints.checked_sub(1).and_then(|last| self.hint_rows.get(last)).copied();
        if let Some(row) = last_hinted.filter(|row| offset < self.offset_of_row(*row, hint_height)) {
            return RowPlace { row, is_in_hint: true };
        }
        let gap_rows = gap_end.filter(|(_, end)| offset >= *end).map_or(0, |(gap, _)| gap.rows);
        let row = DisplayRow::new(to_count(offset - to_float(hints) * hint_height - to_float(gap_rows))).max(last_hinted.unwrap_or_default());
        // A float that is rounded down must not lead to the row above.
        let next = DisplayRow::new(row.get().saturating_add(1));
        RowPlace { row: if offset < self.offset_of_row(next, hint_height) { row } else { next }, is_in_hint: false }
    }

    /// Returns what is `offset` heights of a row down in a text with rooms. In a room is the row above it, or the first one when there is none.
    fn place_among_rooms(&self, offset: f32, hint_height: f32) -> RowPlace {
        // No row begins above its own number.
        let (mut first, mut end) = (0, to_count(offset).saturating_add(1));
        while first < end {
            let middle = usize::midpoint(first, end);
            if self.offset_of_row(DisplayRow::new(middle), hint_height) <= offset { first = middle.saturating_add(1) } else { end = middle }
        }
        let below = DisplayRow::new(first);
        let is_in_hint = self.has_hint(below) && offset >= self.offset_of_row(below, hint_height) - hint_height;
        RowPlace { row: if is_in_hint { below } else { DisplayRow::new(first.saturating_sub(1)) }, is_in_hint }
    }

    /// Returns the lines of both compared texts that are `offset` heights of a row down, with hints that are `hint_height` high, or `None` when the text is not
    /// compared. Below the last row are its lines.
    pub fn compared_lines_at(&self, offset: f32, hint_height: f32) -> Option<ComparedRow> {
        let compared = self.compared.as_ref()?;
        let (place, _) = self.compared_place_at(compared, offset.max(0.0), hint_height);
        compared.row(place.min(compared.row_count().saturating_sub(1)))
    }

    /// Returns the row of the comparison that is `offset` heights of a row down, and whether the room of a hint above it is there. In a gap of either text is
    /// the row that it stands below.
    fn compared_place_at(&self, compared: &ComparedRows, offset: f32, hint_height: f32) -> (usize, bool) {
        // Every offset is worked out as `Self::offset_of_row` does it, so that each row is found at its own.
        let mut gap_rows = 0;
        if let Some((above, rows)) = compared.place_of_gap(self.gap) {
            let hints = to_float(self.hints_above_place(compared, above)) * hint_height;
            let top = above.saturating_add(1);
            if offset >= to_float(top.saturating_add(rows)) + hints {
                gap_rows = rows;
            } else if offset >= to_float(top) + hints {
                return (above, false);
            }
        }
        let top_of = |place: usize| to_float(place.saturating_add(self.gap_rows_above_place(compared, place)));
        let place_of = |index: usize| self.hint_rows.get(index).map(|row| compared.place_of(*row)).or_else(|| compared.place_beside(index));
        // Only one of the texts has hints, so those of this one or those beside it are all there are.
        let (mut first, mut end) = (0, self.hint_rows.len().max(compared.beside_count()));
        while first < end {
            let middle = usize::midpoint(first, end);
            let top = place_of(middle).map_or(f32::INFINITY, |place| top_of(place) + to_float(middle) * hint_height);
            if top <= offset { first = middle.saturating_add(1) } else { end = middle }
        }
        let last_hinted = first.checked_sub(1).and_then(place_of);
        let room = to_float(first) * hint_height;
        if let Some(place) = last_hinted.filter(|place| offset < top_of(*place) + room) {
            return (place, true);
        }
        let place = to_count(offset - room - to_float(gap_rows)).max(last_hinted.unwrap_or_default());
        // A float that is rounded down must not lead to the row above.
        let next = place.saturating_add(1);
        (if offset < top_of(next) + room { place } else { next }, false)
    }

    /// Returns how many hints of both texts stand above the row `place` of the comparison, its own one included.
    fn hints_above_place(&self, compared: &ComparedRows, place: usize) -> usize {
        self.hint_rows.partition_point(|row| compared.place_of(*row) <= place).saturating_add(compared.hints_beside_above(place))
    }

    /// Returns how many heights of a row the gap of either text takes above the row `place` of the comparison.
    fn gap_rows_above_place(&self, compared: &ComparedRows, place: usize) -> usize {
        compared.place_of_gap(self.gap).filter(|(above, _)| *above < place).map_or(0, |(_, rows)| rows)
    }

    /// Returns the offset at which `gap` ends, with hints that are `hint_height` high: where the row below it begins, or the hint of that row.
    fn gap_end(&self, gap: RowGap, hint_height: f32) -> f32 {
        let next = DisplayRow::new(gap.row.get().saturating_add(1));
        self.offset_of_row(next, hint_height) - if self.has_hint(next) { hint_height } else { 0.0 }
    }

    /// Returns how many hints that are `hint_height` high begin at `offset` or above it.
    fn hints_begun_at(&self, offset: f32, hint_height: f32) -> usize {
        let (mut first, mut end) = (0, self.hint_rows.len());
        while first < end {
            let middle = usize::midpoint(first, end);
            let top_of = |row: &DisplayRow| to_float(row.get()) + to_float(middle) * hint_height + to_float(self.gap_rows_above(*row));
            let top = self.hint_rows.get(middle).map_or(f32::INFINITY, top_of);
            if top <= offset { first = middle.saturating_add(1) } else { end = middle }
        }
        first
    }

    /// Returns the hidden lines, in ranges that are in order and do not overlap.
    pub(crate) fn hidden_lines(&self) -> &[RangeInclusive<usize>] {
        &self.hidden
    }

    /// Returns the rows of the compared text while its summary hides equal lines.
    fn folding(&self) -> Option<&ComparedRows> {
        self.compared.as_ref().filter(|compared| compared.summary().is_some())
    }

    /// Returns the lines that one row stands for in the summary of a comparison and of which `line` is one, if it is (COMPARE-055). The row is that of the
    /// first one.
    pub fn folded_at(&self, line: LineIndex) -> Option<FoldedLines> {
        self.compared.as_ref()?.folded_at(line)
    }

    /// Returns whether `line` is hidden inside a collapsed region or folded in the summary of a comparison. The text of no folded line is seen, also not
    /// that of the first one.
    pub fn is_hidden(&self, line: LineIndex) -> bool {
        if self.folded_at(line).is_some() {
            return true;
        }
        let index = self.hidden.partition_point(|range| *range.end() < line.get());
        self.hidden.get(index).is_some_and(|range| range.contains(&line.get()))
    }

    /// Returns the row showing `line`; a hidden line shows as the row of the visible line above it.
    pub fn row_of_line(&self, line: LineIndex) -> DisplayRow {
        let line = line.get().min(self.line_count.saturating_sub(1));
        if let Some(compared) = self.folding() {
            return compared.row_of_line(LineIndex::new(line));
        }
        let index = self.hidden.partition_point(|range| *range.end() < line);
        let hidden_before = index.checked_sub(1).and_then(|before| self.hidden_through.get(before)).copied().unwrap_or_default();
        match self.hidden.get(index) {
            Some(range) if range.contains(&line) => DisplayRow::new(range.start().saturating_sub(1).saturating_sub(hidden_before)),
            _ => DisplayRow::new(line.saturating_sub(hidden_before)),
        }
    }

    /// Returns the line shown in `row`; rows past the end show the last visible line.
    pub fn line_of_row(&self, row: DisplayRow) -> LineIndex {
        let row = row.get().min(self.row_count().saturating_sub(1));
        if let Some(compared) = self.folding() {
            return compared.line_of_row(DisplayRow::new(row));
        }
        let index = self.start_rows.partition_point(|start_row| *start_row <= row);
        let hidden_before = index.checked_sub(1).and_then(|before| self.hidden_through.get(before)).copied().unwrap_or_default();
        LineIndex::new(row.saturating_add(hidden_before).min(self.line_count.saturating_sub(1)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/display_map.rs"]
mod tests;
