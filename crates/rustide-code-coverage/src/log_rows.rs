//! The [`LogRows`] type: the lines of the output "Code Coverage" as rows of the view Log (COVERAGE-050, COVERAGE-092).

use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows};
use rustide_workspace::OutputSnapshot;

/// The lines of the output at one moment. They belong to the output, and nothing is copied. A line's key is its number since the output's start.
#[derive(Debug, Clone, Default)]
pub(crate) struct LogRows {
    /// The lines.
    lines: OutputSnapshot,
    /// The number and the length of the widest line, about.
    widest: Option<(u64, usize)>,
}

impl LogRows {
    /// Returns the rows for `lines`, which came after these. Only the lines that are new are measured.
    pub(crate) fn followed_by(&self, lines: OutputSnapshot) -> Self {
        let (count, known_count) = (lines.line_count(), self.lines.line_count());
        let known_end = known_count.checked_sub(1).map(|last| self.lines.number_of(last));
        let is_same_output = lines.emptied_count() == self.lines.emptied_count();
        let first_new = known_end.filter(|_| is_same_output).and_then(|end| lines.index_of(end)).map_or(0, |index| index.saturating_add(1));
        let kept = self.widest.filter(|(number, _)| is_same_output && lines.index_of(*number).is_some());
        let widest = (first_new..count).fold(kept, |widest, index| {
            let length = lines.line(index).map_or(0, |line| line.text.len());
            if widest.is_some_and(|(_, known)| known >= length) { widest } else { Some((lines.number_of(index), length)) }
        });
        Self { lines, widest }
    }

    /// Returns the text of the line at `position`.
    pub(crate) fn text(&self, position: usize) -> Option<&str> {
        self.lines.line(position).map(|line| line.text)
    }
}

impl ListRows for LogRows {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.lines.line_count()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        (position < self.lines.line_count()).then(|| self.lines.number_of(position))
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.lines.index_of(key)
    }

    fn can_be_selected(&self, _key: u64) -> bool {
        false
    }

    fn widest_row(&self) -> Option<usize> {
        self.position(self.widest?.0)
    }
}

/// Returns the one column, and what the list shows in it.
pub(crate) fn log_content() -> ColumnListContent<LogRows> {
    ColumnListContent {
        columns: vec![ListColumn { id: "text", heading: "", width: ColumnWidth::Rest, has_tooltip: false }],
        cells: |rows, position| rows.text(position).map(|text| vec![ListCell::long_text(text)]).unwrap_or_default(),
        full_text: |_, _, _| None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/log_rows.rs"]
mod tests;
