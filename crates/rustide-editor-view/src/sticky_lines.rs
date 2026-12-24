//! Which lines stay at the top of a view of a text (STICKY-001 to STICKY-005).

use std::ops::Range;

use rustide_editor::{DisplayMap, DisplayRow, EditorModel, StructureKind, StructureRegion, to_float};
use rustide_text::{LineIndex, TextSnapshot};

use crate::sticky_settings::StickyLinePreference;

/// A line that stays at the top of a view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StickyLine {
    /// The line.
    pub(crate) line: LineIndex,
    /// The row that it is in the text.
    pub(crate) row: DisplayRow,
    /// How far below the top of the view it is drawn, in heights of a row.
    pub(crate) top: f32,
}

/// How many lines stay at most in a view, and which of too many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StickyLimit {
    /// The number, which is 0 where none stays.
    pub(crate) count: usize,
    /// Which ones stay when there are more.
    pub(crate) preferred: StickyLinePreference,
}

/// A block whose first line can stay.
#[derive(Debug, Clone, Copy, PartialEq)]
struct StickyBlock {
    /// Its first line, which has its name.
    line: LineIndex,
    /// The row of that line.
    row: DisplayRow,
    /// The row on which it closes.
    close_row: DisplayRow,
    /// How far down the text its first line begins, in heights of a row.
    start: f32,
    /// How far down the text it ends.
    end: f32,
}

impl StickyBlock {
    /// Returns the block of `region` when its first line can stay (STICKY-002).
    fn of_region(region: &StructureRegion, model: &EditorModel, snapshot: &TextSnapshot, hint_height: f32) -> Option<Self> {
        let outlining = model.outlining();
        let display = outlining.display_map();
        let line = region.start_line(snapshot);
        if region.kind != StructureKind::Block || display.is_hidden(line) || outlining.is_collapsed(region) {
            return None;
        }
        let (row, close_row) = (display.row_of_line(line), display.row_of_line(region.close_line(snapshot)));
        let is_only_brace = || snapshot.line_text(line).is_none_or(|text| text.trim() == "{");
        if close_row <= row || is_only_brace() {
            return None;
        }
        let offset_of = |shown: DisplayRow| display.offset_of_row(shown, hint_height);
        Some(Self { line, row, close_row, start: offset_of(row), end: offset_of(close_row) + 1.0 })
    }
}

/// The blocks around some rows of a text, which tell what lines stay when one of these rows is at the top of the view. All places are in heights of a row, with
/// the hints and the row gap between the rows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StickyBlocks {
    /// The blocks in the order in which they begin, one for each row.
    blocks: Vec<StickyBlock>,
    /// How many lines stay, and which.
    limit: StickyLimit,
}

impl StickyBlocks {
    /// Returns the blocks of `model` that matter while the top of the view is anywhere in `tops`. Only those that reach the rows there are looked at
    /// (STICKY-041). A hint is `hint_height` high.
    pub(crate) fn around(model: &EditorModel, hint_height: f32, tops: Range<f32>, limit: StickyLimit) -> Self {
        if limit.count == 0 || tops.end <= 0.0 {
            return Self { blocks: Vec::new(), limit };
        }
        let (snapshot, outlining) = (model.snapshot(), model.outlining());
        let display = outlining.display_map();
        let first_line = line_at(display, tops.start, hint_height);
        let last_line = line_at(display, tops.end + to_float(limit.count) + 1.0, hint_height);
        let reached = snapshot.line_start(first_line).unwrap_or_default()..snapshot.line_end(last_line).unwrap_or_else(|| snapshot.length());
        let regions = outlining.regions().reaching(reached);
        let mut blocks: Vec<StickyBlock> = regions.filter_map(|region| StickyBlock::of_region(&region, model, &snapshot, hint_height)).collect();
        // Of several blocks that begin in a line, the longest decides how long it stays (STICKY-002).
        blocks.sort_by(|first, second| first.row.cmp(&second.row).then(second.close_row.cmp(&first.close_row)));
        blocks.dedup_by_key(|block| block.row);
        // Where the last line of a block is the first one of the next, as in `} else {`, that line pushes the block out and stays itself (STICKY-003).
        let rows: Vec<DisplayRow> = blocks.iter().map(|block| block.row).collect();
        for block in &mut blocks {
            if rows.binary_search(&block.close_row).is_ok() {
                block.end -= 1.0;
            }
        }
        Self { blocks, limit }
    }

    /// Returns the lines that stay when the view is scrolled `top` down, from top to bottom.
    pub(crate) fn lines_at(&self, top: f32) -> Vec<StickyLine> {
        if top <= 0.0 {
            return Vec::new();
        }
        // The blocks that begin above the row below `covered` lines, and go on there.
        let around = |covered: usize| {
            let edge = to_float(covered);
            self.blocks.iter().filter(move |block| block.start - top < edge && block.end - top > edge)
        };
        let mut count = 0_usize;
        while count < self.limit.count && around(count).count() > count {
            count = count.saturating_add(1);
        }
        let Some(last) = count.checked_sub(1) else { return Vec::new() };
        let shown: Vec<&StickyBlock> = if count == self.limit.count && self.limit.preferred == StickyLinePreference::Inner {
            let edge = to_float(last);
            let mut innermost: Vec<&StickyBlock> =
                self.blocks.iter().rev().filter(|block| block.start - top <= edge && block.end - top > edge).take(count).collect();
            innermost.reverse();
            innermost
        } else {
            around(last).take(count).collect()
        };
        let places = shown.into_iter().enumerate();
        places.map(|(index, block)| StickyLine { line: block.line, row: block.row, top: to_float(index).min(block.end - top - 1.0) }).collect()
    }

    /// Returns how much of the view the lines cover when it is scrolled `top` down.
    pub(crate) fn height_at(&self, top: f32) -> f32 {
        self.lines_at(top).last().map_or(0.0, |line| line.top + 1.0)
    }

    /// Returns how far down to scroll so that what begins at `text` is not covered, as near to `top` as that is possible (STICKY-020). Where that is not
    /// `top` itself, the hint above it, which is `hint` high, comes into view with it.
    pub(crate) fn top_showing(&self, text: f32, hint: f32, top: f32) -> f32 {
        let top = top.min(text);
        if text - top >= self.height_at(top) {
            return top;
        }
        let first = text - hint;
        let candidates = (0..=self.limit.count).map(|covered| (first - to_float(covered)).max(0.0));
        candidates.into_iter().find(|candidate| *candidate <= top && first - candidate >= self.height_at(*candidate)).unwrap_or(0.0)
    }
}

/// Returns the line at `offset` heights of a row below the beginning of the text that `display` shows, or the last one.
fn line_at(display: &DisplayMap, offset: f32, hint_height: f32) -> LineIndex {
    let row = display.place_at(offset.max(0.0), hint_height).row;
    display.line_of_row(row.min(DisplayRow::new(display.row_count().saturating_sub(1))))
}

#[cfg(test)]
#[path = "../tests/unit/sticky_lines.rs"]
mod tests;
