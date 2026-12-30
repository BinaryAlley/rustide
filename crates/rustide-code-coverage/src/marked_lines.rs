//! The [`MarkedLines`] type.

use std::{collections::HashMap, ops::Range, sync::Arc};

use rustide_text::{ByteOffset, LineComparison, LineIndex, TextSnapshot, TextVersion};

use crate::coverage_line::{CoverageLine, LineKind};

/// The lines of a document with coverage, where they are in one version of its text (COVERAGE-012, COVERAGE-040).
#[derive(Debug)]
pub(crate) struct MarkedLines {
    /// The version of the text.
    pub(crate) version: TextVersion,
    /// The lines that have the text that was tested, each with its place in this version and what was measured, in order.
    lines: Vec<(LineIndex, CoverageLine)>,
    /// The place in [`Self::lines`] of each line.
    places: HashMap<usize, usize>,
    /// Where the lines of each kind are in the text, in order.
    ranges: [(LineKind, Arc<[Range<ByteOffset>]>); 3],
}

impl MarkedLines {
    /// Puts `measured`, the lines of the tested text `tested`, on those lines of `current` that still have their text. A line that was changed has none until
    /// it has its text again. This compares the two texts, so it belongs on a background thread.
    pub(crate) fn new(measured: &[CoverageLine], tested: &TextSnapshot, current: &TextSnapshot) -> Self {
        let by_line: HashMap<usize, &CoverageLine> =
            measured.iter().filter_map(|line| Some((usize::try_from(line.line).ok()?.checked_sub(1)?, line))).collect();
        let lines: Vec<(LineIndex, CoverageLine)> = if tested.is_same_text(current) {
            let known = |line: usize| Some((LineIndex::new(line), **by_line.get(&line)?));
            (0..current.line_count()).filter_map(known).collect()
        } else {
            let comparison = LineComparison::new(tested, current);
            let same = comparison.rows().iter().filter(|row| row.is_equal).filter_map(|row| Some((row.left?, row.right?)));
            same.filter_map(|(left, right)| Some((right, **by_line.get(&left.get())?))).collect()
        };
        let ranges = [LineKind::Covered, LineKind::PartiallyCovered, LineKind::Uncovered].map(|kind| {
            let of_kind = lines.iter().filter(|(_, measured_line)| measured_line.kind() == kind);
            (kind, of_kind.filter_map(|(line, _)| Some(current.line_start(*line)?..current.line_end(*line)?)).collect())
        });
        let places = lines.iter().enumerate().map(|(place, (line, _))| (line.get(), place)).collect();
        Self { version: current.version(), lines, places, ranges }
    }

    /// Returns the lines, each with its place in the text and what was measured, in order.
    pub(crate) fn lines(&self) -> &[(LineIndex, CoverageLine)] {
        &self.lines
    }

    /// Returns where the lines of each kind are in the text, in order.
    pub(crate) const fn ranges(&self) -> &[(LineKind, Arc<[Range<ByteOffset>]>); 3] {
        &self.ranges
    }

    /// Returns what was measured of `line` in the version `version` of the text, or `None` when nothing is known of either.
    pub(crate) fn line(&self, line: LineIndex, version: TextVersion) -> Option<&CoverageLine> {
        let place = self.places.get(&line.get()).filter(|_| version == self.version)?;
        self.lines.get(*place).map(|(_, measured)| measured)
    }
}

#[cfg(test)]
#[path = "../tests/unit/marked_lines.rs"]
mod tests;
