//! The [`LineWidths`] type.

use std::{iter, ops::Range};

use rustide_text::{ByteOffset, LineIndex, TextEdit, TextSnapshot};

use crate::{DisplayMap, next_column};

/// The most lines of a block.
const MAXIMUM_BLOCK_LENGTH: usize = 512;

/// How many lines the blocks have at most that a full one is taken apart into, so that each has room for more.
const SPLIT_BLOCK_LENGTH: usize = 256;

/// How many columns each line of a text spans, with the widest line of each block of up to 512 lines, so that finding the widest line of the text takes
/// looking at the blocks and not at the lines, also when the widest line gets shorter or goes (EDITOR-136).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineWidths {
    /// The lines in blocks, of which none is empty.
    blocks: Vec<WidthBlock>,
}

/// Some lines that follow each other.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WidthBlock {
    /// The columns of each line.
    widths: Vec<u32>,
    /// The columns of the widest of them.
    widest: u32,
}

/// Lines that others take the place of, with the columns of these.
#[derive(Debug, Clone)]
pub(crate) struct WidthChange {
    /// The lines that go, by their places in the text before the edit. There is always one.
    lines: Range<usize>,
    /// The columns of the lines that come.
    widths: Vec<u32>,
}

impl LineWidths {
    /// Measures every line of `snapshot`. It looks at the whole text, so a long one is measured in the background.
    pub(crate) fn measured(snapshot: &TextSnapshot, tab_size: usize) -> Self {
        Self::new(&widths_of(snapshot.chars_after(ByteOffset::default()), usize::MAX, tab_size))
    }

    /// Measures the first `character_count` characters of `snapshot`. The lines after them count as empty until they are measured.
    pub(crate) fn measured_at_start(snapshot: &TextSnapshot, character_count: usize, tab_size: usize) -> Self {
        let mut widths = widths_of(snapshot.chars_after(ByteOffset::default()).take(character_count), usize::MAX, tab_size);
        widths.resize(snapshot.line_count(), 0);
        Self::new(&widths)
    }

    /// Creates the widths of lines of `widths` columns.
    fn new(widths: &[u32]) -> Self {
        Self { blocks: widths.chunks(MAXIMUM_BLOCK_LENGTH).map(WidthBlock::new).collect() }
    }

    /// Takes over `changes`, which are those of one edit, in order.
    pub(crate) fn apply(&mut self, changes: &[WidthChange]) {
        // From the end to the start, no change moves the lines of the next one, and the search for its blocks goes on where the one before ended.
        let mut index = self.blocks.len();
        let mut start: usize = self.blocks.iter().map(|block| block.widths.len()).sum();
        for change in changes.iter().rev() {
            while start > change.lines.start
                && let Some(block) = index.checked_sub(1).and_then(|before| self.blocks.get(before))
            {
                index = index.saturating_sub(1);
                start = start.saturating_sub(block.widths.len());
            }
            self.replace(index, start, change);
        }
    }

    /// Returns the columns of the widest line that `display` shows.
    pub(crate) fn widest_shown(&self, display: &DisplayMap) -> usize {
        let mut hidden = display.hidden_lines();
        let mut widest = 0_u32;
        let mut start = 0_usize;
        for block in &self.blocks {
            let end = start.saturating_add(block.widths.len());
            while let Some((_, later)) = hidden.split_first().filter(|(first, _)| *first.end() < start) {
                hidden = later;
            }
            if block.widest > widest {
                let mut shown_from = start;
                for range in hidden.iter().take_while(|range| *range.start() < end) {
                    widest = widest.max(block.widest_in(shown_from.saturating_sub(start)..range.start().saturating_sub(start)));
                    shown_from = range.end().saturating_add(1);
                }
                widest = widest.max(block.widest_in(shown_from.saturating_sub(start)..block.widths.len()));
            }
            start = end;
        }
        usize::try_from(widest).unwrap_or(usize::MAX)
    }

    /// Does `change`, whose lines begin in the block at `index`, which begins with the line `start`.
    fn replace(&mut self, index: usize, start: usize, change: &WidthChange) {
        let (mut last, mut last_start) = (index, start);
        while let Some(block) = self.blocks.get(last)
            && last_start.saturating_add(block.widths.len()) < change.lines.end
        {
            last = last.saturating_add(1);
            last_start = last_start.saturating_add(block.widths.len());
        }
        let kept_before = self.blocks.get(index).and_then(|block| block.widths.get(..change.lines.start.saturating_sub(start))).unwrap_or_default();
        let kept_after = self.blocks.get(last).and_then(|block| block.widths.get(change.lines.end.saturating_sub(last_start)..)).unwrap_or_default();
        let widths = [kept_before, &change.widths, kept_after].concat();
        let length = if widths.len() > MAXIMUM_BLOCK_LENGTH { widths.len().div_ceil(widths.len().div_ceil(SPLIT_BLOCK_LENGTH)) } else { MAXIMUM_BLOCK_LENGTH };
        let end = last.saturating_add(1).min(self.blocks.len());
        self.blocks.splice(index.min(end)..end, widths.chunks(length).map(WidthBlock::new));
    }
}

impl WidthBlock {
    /// Creates the block of lines of `widths` columns.
    fn new(widths: &[u32]) -> Self {
        Self { widths: widths.to_vec(), widest: widths.iter().copied().max().unwrap_or_default() }
    }

    /// Returns the columns of the widest of `lines`, counted from the first one of the block.
    fn widest_in(&self, lines: Range<usize>) -> u32 {
        if lines == (0..self.widths.len()) {
            return self.widest;
        }
        self.widths.get(lines).and_then(|widths| widths.iter().copied().max()).unwrap_or_default()
    }
}

impl WidthChange {
    /// Returns what `edits`, which made `after` from `before`, change. Only the lines they touch are measured, and those beside them, since an edit can take a
    /// line break apart or complete one.
    pub(crate) fn of_edits(edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot, tab_size: usize) -> Vec<Self> {
        // The lines in the text before the edits and after them.
        let mut touched: Vec<(Range<usize>, Range<usize>)> = Vec::with_capacity(edits.len());
        let (mut removed, mut inserted) = (0_usize, 0_usize);
        for edit in edits {
            let (start, end) = (edit.range.start.get(), edit.range.end.get());
            let moved = |offset: usize| offset.saturating_add(inserted).saturating_sub(removed);
            let (old_first, new_first) = (line_at(before, start.saturating_sub(1)), line_at(after, moved(start).saturating_sub(1)));
            removed = removed.saturating_add(end.saturating_sub(start));
            inserted = inserted.saturating_add(edit.text.len());
            let old_end = line_at(before, end.saturating_add(1)).saturating_add(1);
            let new_end = line_at(after, end.saturating_add(inserted).saturating_sub(removed).saturating_add(1)).saturating_add(1);
            match touched.last_mut() {
                Some((old, new)) if old_first < old.end => (old.end, new.end) = (old_end, new_end),
                _ => touched.push((old_first..old_end, new_first..new_end)),
            }
        }
        touched
            .into_iter()
            .map(|(lines, new)| {
                let start = after.line_start(LineIndex::new(new.start)).unwrap_or_default();
                Self { lines, widths: widths_of(after.chars_after(start), new.len(), tab_size) }
            })
            .collect()
    }
}

/// Returns the line that the byte `offset` of `snapshot` is in, or the last one when it is past the end.
fn line_at(snapshot: &TextSnapshot, offset: usize) -> usize {
    snapshot.line_of(ByteOffset::new(offset)).get()
}

/// Returns the columns of the lines that `characters` make, up to `line_count` of them, as [`crate::text_columns`] counts them.
fn widths_of(characters: impl Iterator<Item = char>, line_count: usize, tab_size: usize) -> Vec<u32> {
    let mut rest = characters.peekable();
    let mut has_more = true;
    let lines = iter::from_fn(|| {
        if !has_more {
            return None;
        }
        let mut columns = 0_usize;
        loop {
            match rest.next() {
                Some('\r') => {
                    rest.next_if_eq(&'\n');
                    break;
                }
                Some('\n') => break,
                Some(character) => columns = next_column(columns, character, tab_size),
                None => {
                    has_more = false;
                    break;
                }
            }
        }
        Some(u32::try_from(columns).unwrap_or(u32::MAX))
    });
    lines.take(line_count).collect()
}

#[cfg(test)]
#[path = "../tests/unit/line_widths.rs"]
mod tests;
