//! The [`ErrorListSnapshot`] type.

use std::{collections::HashMap, ops::Range, sync::Arc};

use crate::{EntrySources, ErrorListEntry, ErrorListEntryId, Severity, live_entries::LIVE_ANALYSIS};

/// The entries of an Error List at one moment, in the order shown (ERRORLIST-015). They stay as they are while the list goes on.
///
/// Cloning a snapshot and everything it answers cost the same for ten entries and for a hundred thousand. Letting go of the last clone frees the entries, which
/// takes a while when they are many: do that off the user interface thread.
#[derive(Debug, Clone, Default)]
pub struct ErrorListSnapshot {
    /// The entries, errors before warnings before messages.
    entries: Arc<[ListedEntry]>,
    /// Where each entry is in `entries`.
    positions: Arc<HashMap<ErrorListEntryId, usize>>,
    /// The positions of the entries whose descriptions have several lines, in order, each with how many further lines it and those before it have.
    further_lines: Arc<[(usize, usize)]>,
    /// How many of the entries there are of each severity.
    listed: SeverityCounts,
    /// How many more were reported than the list keeps.
    left_out: SeverityCounts,
    /// The number of the run that began last.
    run_number: Option<u64>,
    /// Whether any source has reported something.
    has_reports: bool,
    /// The sources whose entries these are.
    sources: EntrySources,
}

/// An entry of the Error List.
#[derive(Debug, Clone)]
pub struct ListedEntry {
    /// Its id.
    pub id: ErrorListEntryId,
    /// The name of the source that added it.
    pub source: &'static str,
    /// What it says and where it points to now.
    pub entry: Arc<ErrorListEntry>,
}

impl ListedEntry {
    /// Returns whether the entry is about an open document and was found while typing (DIAG-050).
    pub fn is_live(&self) -> bool {
        self.source == LIVE_ANALYSIS
    }
}

/// A number of entries for each severity.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SeverityCounts {
    /// The errors.
    errors: usize,
    /// The warnings.
    warnings: usize,
    /// The messages.
    messages: usize,
}

impl SeverityCounts {
    /// Counts `count` more entries of `severity`.
    pub(crate) const fn add(&mut self, severity: Severity, count: usize) {
        let counted = match severity {
            Severity::Error => &mut self.errors,
            Severity::Warning => &mut self.warnings,
            Severity::Message => &mut self.messages,
        };
        *counted = counted.saturating_add(count);
    }

    /// Returns the number of entries of `severity`.
    const fn get(self, severity: Severity) -> usize {
        match severity {
            Severity::Error => self.errors,
            Severity::Warning => self.warnings,
            Severity::Message => self.messages,
        }
    }
}

impl ErrorListSnapshot {
    /// Creates the snapshot of `entries`, which are in the order shown, with the numbers of those that are left out, the number of the run, whether any source
    /// has reported something, and the sources that are shown.
    pub(crate) fn new(entries: Vec<ListedEntry>, left_out: SeverityCounts, run_number: Option<u64>, has_reports: bool, sources: EntrySources) -> Self {
        let mut listed = SeverityCounts::default();
        for listed_entry in &entries {
            listed.add(listed_entry.entry.severity, 1);
        }
        let positions = entries.iter().enumerate().map(|(position, listed_entry)| (listed_entry.id, position)).collect();
        let mut line_count = 0_usize;
        let of_entry = |(position, listed_entry): (usize, &ListedEntry)| {
            let further = listed_entry.entry.further_line_count();
            line_count = line_count.saturating_add(further);
            (further > 0).then_some((position, line_count))
        };
        let further_lines = entries.iter().enumerate().filter_map(of_entry).collect();
        Self { entries: entries.into(), positions: Arc::new(positions), further_lines, listed, left_out, run_number, has_reports, sources }
    }

    /// Returns how many lines the descriptions of the entries before `position` have below their first ones, all together (ERRORLIST-004). It takes no longer
    /// for many entries than for few.
    pub fn further_lines_before(&self, position: usize) -> usize {
        let count = self.further_lines.partition_point(|(of_entry, _)| *of_entry < position);
        count.checked_sub(1).and_then(|last| self.further_lines.get(last)).map_or(0, |(_, lines)| *lines)
    }

    /// Returns the snapshot of a list that shows the same sources and was emptied.
    pub(crate) fn emptied(&self) -> Self {
        Self { sources: self.sources, ..Self::default() }
    }

    /// Returns the entries, in the order shown: errors, then warnings, then messages, inside each by project, file and line.
    pub fn entries(&self) -> &[ListedEntry] {
        &self.entries
    }

    /// Returns where the entries of `severity` are in [`Self::entries`]. Hiding a severity leaves out that range, so it needs no new list.
    pub fn range(&self, severity: Severity) -> Range<usize> {
        let before = match severity {
            Severity::Error => 0,
            Severity::Warning => self.listed.errors,
            Severity::Message => self.listed.errors.saturating_add(self.listed.warnings),
        };
        before..before.saturating_add(self.listed.get(severity))
    }

    /// Returns where the entry `id` is in [`Self::entries`], or `None` when it is not in the list any more.
    pub fn position(&self, id: ErrorListEntryId) -> Option<usize> {
        self.positions.get(&id).copied()
    }

    /// Returns the entry `id`, or `None` when it is not in the list any more.
    pub fn entry(&self, id: ErrorListEntryId) -> Option<&ListedEntry> {
        self.entries.get(self.position(id)?)
    }

    /// Returns how many entries of `severity` there are, those that are left out included (ERRORLIST-041).
    pub const fn count(&self, severity: Severity) -> usize {
        self.listed.get(severity).saturating_add(self.left_out.get(severity))
    }

    /// Returns how many entries are left out because the list would have become too long.
    pub const fn left_out_count(&self) -> usize {
        self.left_out.errors.saturating_add(self.left_out.warnings).saturating_add(self.left_out.messages)
    }

    /// Returns the number of the run that began last, such as the build, or `None` when none did.
    pub const fn run_number(&self) -> Option<u64> {
        self.run_number
    }

    /// Returns whether any source has reported something since the list was created or emptied: an entry, or the end of a run or of one of its projects. A run
    /// that only began has reported nothing yet (ERRORLIST-005).
    pub const fn has_reports(&self) -> bool {
        self.has_reports
    }

    /// Returns the sources whose entries these are (DIAG-055).
    pub const fn sources(&self) -> EntrySources {
        self.sources
    }
}
