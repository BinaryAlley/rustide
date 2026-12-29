//! The [`MemoryFindings`] type.

use std::collections::VecDeque;

use rustide_user_interface::{SessionTime, TimeSpan};

/// How long the stretch is over which something is looked at, in milliseconds (MEMPROF-027).
const STRETCH: f64 = 10_000.0;

/// How many milliseconds of such a stretch the collections take at least to be found: 30%.
const LONG_COLLECTIONS: f64 = 0.3 * STRETCH;

/// By how many bytes the large objects grow at least within such a stretch to be found.
const FAST_GROWTH: u64 = 50 * 1_024 * 1_024;

/// How many findings are kept. The oldest go first.
const MOST_FINDINGS: usize = 1_000;

/// How many collections or sizes of one stretch are looked at.
const MOST_SAMPLES: usize = 4_096;

/// What was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FindingKind {
    /// The program spent much of its time collecting garbage.
    LongCollections,
    /// The large objects have grown fast.
    LargeObjectGrowth,
}

impl FindingKind {
    /// Returns its name in the state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::LongCollections => "longCollections",
            Self::LargeObjectGrowth => "largeObjectGrowth",
        }
    }

    /// Returns what a person reads of it.
    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::LongCollections => "Collecting garbage took more than 30% of the time",
            Self::LargeObjectGrowth => "Large objects grew fast",
        }
    }
}

/// Something that stands out in the memory over the time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MemoryFinding {
    /// What it is.
    pub(crate) kind: FindingKind,
    /// When it was.
    pub(crate) span: TimeSpan,
}

/// Finds what stands out while the program runs, from one number to the next, so that no number costs more than those of the last ten seconds (MEMPROF-027).
#[derive(Debug, Default)]
pub(crate) struct MemoryFindings {
    /// What was found, in the order of time.
    found: Vec<MemoryFinding>,
    /// The end of each collection of the present stretch for which the program stood still, and how many milliseconds it took.
    pauses: VecDeque<(SessionTime, f64)>,
    /// The sizes of the large objects in the present stretch.
    large: VecDeque<(SessionTime, u64)>,
}

impl MemoryFindings {
    /// Returns what was found, in the order of time.
    pub(crate) fn found(&self) -> &[MemoryFinding] {
        &self.found
    }

    /// Takes note that a collection for which the program stood still has ended at `end` and took `took` milliseconds.
    pub(crate) fn add_pause(&mut self, end: SessionTime, took: f64) {
        keep_stretch(&mut self.pauses, end);
        self.pauses.push_back((end, took));
        let sum: f64 = self.pauses.iter().map(|(_, pause)| pause).sum();
        if let Some((first, pause)) = self.pauses.front().copied().filter(|_| sum > LONG_COLLECTIONS) {
            let start = SessionTime::from_milliseconds(first.milliseconds() - pause);
            self.note(FindingKind::LongCollections, TimeSpan::new(start, end));
        }
    }

    /// Takes note that the large objects have `bytes` at `time`.
    pub(crate) fn add_large(&mut self, time: SessionTime, bytes: u64) {
        keep_stretch(&mut self.large, time);
        let smallest = self.large.iter().copied().min_by_key(|(_, before)| *before);
        self.large.push_back((time, bytes));
        let has_grown = |before: u64| bytes >= before.saturating_mul(2) && bytes.saturating_sub(before) >= FAST_GROWTH;
        if let Some((start, _)) = smallest.filter(|(_, before)| has_grown(*before)) {
            self.note(FindingKind::LargeObjectGrowth, TimeSpan::new(start, time));
        }
    }

    /// Adds a finding of `kind` in `span`, which goes on the last one of this kind when both touch.
    fn note(&mut self, kind: FindingKind, span: TimeSpan) {
        if let Some(last) = self.found.iter_mut().rev().find(|finding| finding.kind == kind).filter(|last| last.span.end() >= span.start()) {
            last.span = TimeSpan::new(last.span.start().earlier_of(span.start()), span.end());
            return;
        }
        if self.found.len() >= MOST_FINDINGS {
            self.found.remove(0);
        }
        self.found.push(MemoryFinding { kind, span });
    }
}

/// Removes from `samples` what is too old at `now`, or too much.
fn keep_stretch<T>(samples: &mut VecDeque<(SessionTime, T)>, now: SessionTime) {
    let is_old = |time: SessionTime| now.milliseconds() - time.milliseconds() > STRETCH;
    while samples.len() >= MOST_SAMPLES || samples.front().is_some_and(|(time, _)| is_old(*time)) {
        samples.pop_front();
    }
}

#[cfg(test)]
#[path = "../tests/unit/memory_findings.rs"]
mod tests;
