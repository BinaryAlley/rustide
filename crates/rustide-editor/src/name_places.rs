//! The [`NamePlaces`] type.

use std::{collections::HashMap, ops::Range, sync::Arc};

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{ColumnLayout, EditorError, LineLayout, TextMarks, text_columns};

/// All places of one text where a name stands that is being renamed, with what drawing another name there needs to know of them (RENAME-011). It is worked out
/// once, so that another name costs the same with 100,000 places as with one.
#[derive(Debug, PartialEq, Eq)]
pub struct NamePlaces {
    /// The text.
    snapshot: TextSnapshot,
    /// The places, in order and none over another.
    ranges: Arc<[Range<ByteOffset>]>,
    /// The lines that have places, counted from 0, in order and joined where they follow each other.
    lines: Arc<[Range<usize>]>,
    /// For each number of places that a line has, the columns that the widest of these lines takes besides them.
    columns_besides: Vec<(usize, usize)>,
}

impl NamePlaces {
    /// Takes `ranges`, the places in `snapshot`, whose characters take the columns that `layout` says. This looks at every place and its line, so it belongs on
    /// a background thread when there can be many.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::MarksOutOfOrder`] when the places overlap or are out of order, or one is not inside a line of the text.
    pub fn new(snapshot: TextSnapshot, ranges: Arc<[Range<ByteOffset>]>, layout: ColumnLayout) -> Result<Self, EditorError> {
        TextMarks::new(Arc::clone(&ranges), snapshot.version())?;
        let mut lines: Vec<Range<usize>> = Vec::new();
        let mut columns_besides: HashMap<usize, usize> = HashMap::new();
        let mut rest = &*ranges;
        while let Some(first) = rest.first() {
            let line = snapshot.line_of(first.start);
            let end = snapshot.line_end(line).unwrap_or_default();
            let (on_line, others) = rest.split_at(rest.partition_point(|range| range.start <= end));
            if let Some(outside) = on_line.iter().find(|range| range.end > end) {
                return Err(EditorError::MarksOutOfOrder { offset: outside.start });
            }
            // Only a place behind the end of the text is on no line, and would never be passed.
            if on_line.is_empty() {
                return Err(EditorError::MarksOutOfOrder { offset: first.start });
            }
            let besides = columns_beside(&snapshot, line, on_line, layout);
            let widest = columns_besides.entry(on_line.len()).or_default();
            *widest = besides.max(*widest);
            match lines.last_mut().filter(|last| last.end == line.get()) {
                Some(last) => last.end = line.get().saturating_add(1),
                None => lines.push(line.get()..line.get().saturating_add(1)),
            }
            rest = others;
        }
        Ok(Self { snapshot, ranges, lines: lines.into(), columns_besides: columns_besides.into_iter().collect() })
    }

    /// Returns the text that the places are in.
    pub const fn snapshot(&self) -> &TextSnapshot {
        &self.snapshot
    }

    /// Returns the places, in order.
    pub const fn ranges(&self) -> &Arc<[Range<ByteOffset>]> {
        &self.ranges
    }

    /// Returns the lines that have places, counted from 0, in order and joined where they follow each other.
    pub const fn lines(&self) -> &Arc<[Range<usize>]> {
        &self.lines
    }

    /// Returns how many columns the widest of the lines with places takes when each name takes `name_columns`, or a few more when a tab follows a name.
    pub(crate) fn widest_columns(&self, name_columns: usize) -> usize {
        self.columns_besides.iter().map(|(count, besides)| count.saturating_mul(name_columns).saturating_add(*besides)).max().unwrap_or_default()
    }
}

/// Returns how many columns `line` of `snapshot` takes besides the names at `places`, which are on it. A tab behind a name takes as many as it can at most.
fn columns_beside(snapshot: &TextSnapshot, line: LineIndex, places: &[Range<ByteOffset>], layout: ColumnLayout) -> usize {
    let start = snapshot.line_start(line).unwrap_or_default();
    let text = snapshot.line_text(line).unwrap_or_default();
    let columns = text_columns(&text, LineLayout::with_names(layout, start, places, "", 0));
    let has_tab_behind = places.first().and_then(|first| text.get(first.end.get().saturating_sub(start.get())..)).is_some_and(|behind| behind.contains('\t'));
    if has_tab_behind { columns.saturating_add(layout.tab_size().saturating_sub(1)) } else { columns }
}

#[cfg(test)]
#[path = "../tests/unit/name_places.rs"]
mod tests;
