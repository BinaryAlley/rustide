//! The [`CoverageTotals`] type: the numbers of the view Summary (COVERAGE-057), and its rows.

use std::{collections::HashSet, sync::Arc};

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows, local_time_text};

use crate::{
    coverage_columns::{number_text, share_text},
    coverage_results::{CoverageNumbers, CoverageResults},
    coverage_rows::FileMarks,
    coverage_service::RunCoverage,
};

/// The numbers of a whole run, whatever the table of classes leaves out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct CoverageTotals {
    /// How many assemblies have a class.
    pub(crate) assemblies: usize,
    /// How many classes there are.
    pub(crate) classes: usize,
    /// How many source files.
    pub(crate) files: usize,
    /// The lines and branches.
    pub(crate) numbers: CoverageNumbers,
}

impl CoverageTotals {
    /// Returns the numbers of `results` without the classes and files that `files` closes. While nothing is closed, only the classes are counted. Otherwise
    /// this goes through all lines, so it belongs on a background thread.
    pub(crate) fn new(results: &CoverageResults, files: &FileMarks) -> Self {
        let class_counts = results.assemblies().iter().map(|assembly| assembly.classes.iter().filter(|class| files.may_tell(class)).count());
        let (assemblies, classes) = class_counts
            .filter(|count| *count > 0)
            .fold((0_usize, 0_usize), |(assemblies, classes), count| (assemblies.saturating_add(1), classes.saturating_add(count)));
        if files.closed.is_empty() {
            return Self { assemblies, classes, files: results.files().len(), numbers: results.summary() };
        }
        let told: HashSet<u32> = (0_u32..).zip(results.files()).map(|(number, _)| number).filter(|number| !files.closed.contains(number)).collect();
        Self { assemblies, classes, files: told.len(), numbers: results.numbers_of(|number| told.contains(&number)) }
    }
}

/// The rows of the view Summary: what is counted, and the number. Clones share them.
#[derive(Debug, Clone, Default)]
pub(crate) struct SummaryRows(Arc<Vec<(&'static str, String)>>);

impl SummaryRows {
    /// Returns the rows for `run` with the numbers `totals`.
    pub(crate) fn new(run: &RunCoverage, totals: CoverageTotals) -> Self {
        let CoverageTotals { assemblies, classes, files, numbers } = totals;
        let count = |number: usize| number_text(u64::try_from(number).unwrap_or(u64::MAX));
        let share = |part: u64, whole: u64| {
            let of_all = format!("({} of {})", number_text(part), number_text(whole));
            share_text(part, whole).map_or_else(|| of_all.clone(), |share| format!("{share} {of_all}"))
        };
        Self(Arc::new(vec![
            ("Run ended", local_time_text(run.ended_at).unwrap_or_default()),
            ("Tests", count(run.test_count)),
            ("Assemblies", count(assemblies)),
            ("Classes", count(classes)),
            ("Files", count(files)),
            ("Covered lines", number_text(numbers.covered_lines)),
            ("Uncovered lines", number_text(numbers.uncovered_lines())),
            ("Coverable lines", number_text(numbers.coverable_lines)),
            ("Total lines", number_text(numbers.total_lines)),
            ("Line coverage", share(numbers.covered_lines, numbers.coverable_lines)),
            ("Covered branches", number_text(numbers.covered_branches)),
            ("Total branches", number_text(numbers.branches)),
            ("Branch coverage", share(numbers.covered_branches, numbers.branches)),
        ]))
    }

    /// Returns the rows, each as what is counted and the number.
    pub(crate) fn rows(&self) -> &[(&'static str, String)] {
        &self.0
    }
}

impl ListRows for SummaryRows {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        (position < self.0.len()).then_some(position)
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.key_at(key)
    }

    fn can_be_selected(&self, _key: usize) -> bool {
        false
    }
}

/// Returns the two columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn summary_content(metrics: &ThemeMetrics) -> ColumnListContent<SummaryRows> {
    ColumnListContent {
        columns: vec![
            ListColumn { id: "counted", heading: "", width: ColumnWidth::Fixed(metrics.coverage_summary_name_width), has_tooltip: false },
            ListColumn { id: "value", heading: "", width: ColumnWidth::Rest, has_tooltip: false },
        ],
        cells: |rows, position| {
            rows.rows().get(position).map(|(counted, value)| vec![ListCell::text(&format!("{counted}:")).bold(), ListCell::text(value)]).unwrap_or_default()
        },
        full_text: |_, _, _| None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/summary_rows.rs"]
mod tests;
