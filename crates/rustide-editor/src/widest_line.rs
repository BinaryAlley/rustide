//! The [`WidestLine`] type.

use rustide_text::{TextEdit, TextSnapshot};

use crate::{ColumnLayout, DisplayMap, LineMeasuring, LineWidths, line_widths::WidthChange};

/// How many characters are measured while a text is opened. A longer text is measured in the background.
const MEASURED_WHEN_OPENED: usize = 64 * 1024;

/// How many columns the widest line of a document spans that is not hidden (EDITOR-136). It is worked out when the text or the rows change, so asking for it
/// costs nothing.
#[derive(Debug, Clone)]
pub(crate) struct WidestLine {
    /// The columns of each line.
    widths: LineWidths,
    /// The columns of the widest one that shows.
    columns: usize,
    /// How many columns each character takes.
    layout: ColumnLayout,
    /// What is missing while only the start of the text was measured.
    waiting: Option<Waiting>,
}

/// What [`WidestLine`] keeps until the whole text was measured.
#[derive(Debug, Clone)]
struct Waiting {
    /// The measuring.
    measuring: LineMeasuring,
    /// What each edit made since the text was opened has changed.
    changes: Vec<Vec<WidthChange>>,
}

impl WidestLine {
    /// Measures `snapshot`, which was just opened or is laid out in another way now, and is shown as `display` says, or only its start when it is long.
    pub(crate) fn new(snapshot: &TextSnapshot, layout: impl Into<ColumnLayout>, display: &DisplayMap) -> Self {
        let layout = layout.into();
        let widths = LineWidths::measured_at_start(snapshot, MEASURED_WHEN_OPENED, layout);
        let is_long = snapshot.length().get() > MEASURED_WHEN_OPENED;
        let waiting = is_long.then(|| Waiting { measuring: LineMeasuring::new(snapshot.clone(), layout), changes: Vec::new() });
        Self { columns: widths.widest_shown(display), widths, layout, waiting }
    }

    /// Returns the columns.
    pub(crate) const fn columns(&self) -> usize {
        self.columns
    }

    /// Returns how many columns each character took when the lines were measured.
    pub(crate) const fn layout(&self) -> ColumnLayout {
        self.layout
    }

    /// Returns the measuring of the whole text while it is missing.
    pub(crate) fn measuring(&self) -> Option<LineMeasuring> {
        self.waiting.as_ref().map(|waiting| waiting.measuring.clone())
    }

    /// Takes over `widths`, what the measuring gave, with every edit made since the text was opened. Without a measuring that is missing nothing happens.
    pub(crate) fn finish_measuring(&mut self, mut widths: LineWidths, display: &DisplayMap) {
        let Some(waiting) = self.waiting.take() else { return };
        for changes in &waiting.changes {
            widths.apply(changes);
        }
        self.widths = widths;
        self.follow_rows(display);
    }

    /// Follows `edits`, which made `after` from `before`. The rows follow with [`Self::follow_rows`].
    pub(crate) fn apply_edits(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        let changes = WidthChange::of_edits(edits, before, after, self.layout);
        self.widths.apply(&changes);
        if let Some(waiting) = &mut self.waiting {
            waiting.changes.push(changes);
        }
    }

    /// Finds the widest line that shows as `display` says now.
    pub(crate) fn follow_rows(&mut self, display: &DisplayMap) {
        self.columns = self.widths.widest_shown(display);
    }
}

#[cfg(test)]
#[path = "../tests/unit/widest_line.rs"]
mod tests;
