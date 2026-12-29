//! The [`MemoryTimeline`] type.

use std::{collections::BTreeMap, time::Duration};

use rustide_process_diagnostics::{EndedCollection, HeapFact, HeapSizes, ProcessDiagnosticsEvent};
use rustide_user_interface::{CollectionMarks, SessionTime, TimeSpan, TimeView, ValueSeries, nearest_whole};

use crate::{
    memory_area::{AreaSizes, MemoryArea},
    memory_findings::MemoryFindings,
    numbers::bytes_number,
    profiled_session::sentence,
};

/// How many points each area keeps. Older ones are joined then (MEMPROF-029). At four to five a second that is an hour in full.
const POINTS: usize = 16_384;

/// The largest size that is believed (MEMPROF-029).
const LARGEST_SIZE: u64 = 1 << 50;

/// How many collections can have begun without an end. The oldest is forgotten then.
const MOST_OPEN: usize = 64;

/// The memory of a program over the time that it runs (MEMPROF-021, MEMPROF-023). What it keeps is limited, and what it costs to draw depends on the width
/// alone (MEMPROF-029).
#[derive(Debug)]
pub(crate) struct MemoryTimeline {
    /// How high each area reaches, in bytes from the ground up, in the order of [`MemoryArea::ALL`]. All get their points at the same times.
    tops: [ValueSeries; 6],
    /// How large the parts of the heap are, once the runtime has told it.
    heap: Option<HeapSizes>,
    /// Whether a collection has told these sizes, so that the counters are not needed for them any more.
    has_measured: bool,
    /// How many bytes were allocated since the last collection.
    allocated: u64,
    /// The private bytes of the process, once the operating system has told them.
    private_bytes: u64,
    /// The generations of the collections that have begun, by their numbers.
    began: BTreeMap<u32, u8>,
    /// The collections that have ended.
    collections: CollectionMarks,
    /// What stands out.
    findings: MemoryFindings,
    /// The time of the last number of the operating system.
    last_usage: SessionTime,
    /// The time of the last fact of the runtime.
    last_fact: SessionTime,
    /// The time up to which anything is known.
    now: SessionTime,
    /// Why the operating system or the runtime tells nothing.
    problem: Option<String>,
}

impl MemoryTimeline {
    /// Creates a time line on which nothing has happened.
    pub(crate) fn new() -> Self {
        Self {
            tops: [(); 6].map(|()| ValueSeries::with_capacity(POINTS)),
            heap: None,
            has_measured: false,
            allocated: 0,
            private_bytes: 0,
            began: BTreeMap::new(),
            collections: CollectionMarks::default(),
            findings: MemoryFindings::default(),
            last_usage: SessionTime::default(),
            last_fact: SessionTime::default(),
            now: SessionTime::default(),
            problem: None,
        }
    }

    /// Takes in what was found out about the program. What cannot be true is left out (MEMPROF-124).
    pub(crate) fn take(&mut self, event: &ProcessDiagnosticsEvent) {
        match event {
            ProcessDiagnosticsEvent::UsageMeasured(usage) => self.take_usage(usage.time.into(), usage.private_bytes),
            ProcessDiagnosticsEvent::GarbageCollected(collection) => {
                if self.began.len() >= MOST_OPEN {
                    self.began.pop_first();
                }
                self.began.insert(collection.number, u8::try_from(collection.generation.number()).unwrap_or_default());
            }
            ProcessDiagnosticsEvent::HeapTold { time, fact } => self.take_fact((*time).into(), *fact),
            ProcessDiagnosticsEvent::SourceFailed { error, .. } => self.problem = Some(sentence(error)),
            ProcessDiagnosticsEvent::ExceptionThrown(_) => {}
        }
    }

    /// Takes the private bytes at `time`.
    fn take_usage(&mut self, time: SessionTime, bytes: u64) {
        if time < self.last_usage || bytes > LARGEST_SIZE {
            return;
        }
        self.last_usage = time;
        self.private_bytes = bytes;
        self.add_point(time);
    }

    /// Takes what the runtime tells of its heap at `time`. It tells it a moment later, so the operating system can have been asked at a later time already.
    fn take_fact(&mut self, time: SessionTime, fact: HeapFact) {
        if time < self.last_fact {
            return;
        }
        self.last_fact = time;
        match fact {
            HeapFact::Measured(sizes) => {
                (self.heap, self.has_measured, self.allocated) = (Some(sizes), true, 0);
                self.findings.add_large(time, sizes.large);
            }
            HeapFact::Counted(sizes) if !self.has_measured => self.heap = Some(sizes),
            HeapFact::Counted(_) => return,
            HeapFact::Allocated(bytes) => self.allocated = self.allocated.saturating_add(bytes).min(LARGEST_SIZE),
            HeapFact::Ended(ended) => {
                self.end_collection(time, ended);
                return;
            }
        }
        self.add_point(time);
    }

    /// Takes note that the collection `ended` was over at `time`, if its beginning is known (MEMPROF-029).
    fn end_collection(&mut self, time: SessionTime, ended: EndedCollection) {
        let Some(generation) = self.began.remove(&ended.number) else { return };
        let took = milliseconds(ended.took);
        self.collections.push_lasting(SessionTime::from_milliseconds(time.milliseconds() - took), generation, took);
        if !ended.is_background {
            self.findings.add_pause(time, took);
        }
        self.now = self.now.later_of(time);
    }

    /// Adds a point to each area with the present sizes.
    fn add_point(&mut self, time: SessionTime) {
        self.now = self.now.later_of(time);
        let mut top = 0_u64;
        let sizes = self.present();
        for (series, bytes) in self.tops.iter_mut().zip(sizes.0) {
            top = top.saturating_add(bytes);
            series.push(time, bytes_number(top));
        }
    }

    /// Returns the sizes that were told last.
    pub(crate) fn present(&self) -> AreaSizes {
        let sizes = self.heap.unwrap_or_default();
        let [youngest, first, second] = sizes.generations;
        let managed = [sizes.large.saturating_add(sizes.pinned), second, first, youngest, self.allocated];
        let rest = managed.iter().fold(self.private_bytes, |rest, bytes| rest.saturating_sub(*bytes));
        let [large, second, first, youngest, allocated] = managed;
        AreaSizes([large, second, first, youngest, allocated, rest])
    }

    /// Returns the private bytes of the process that were told last.
    pub(crate) const fn private_bytes(&self) -> u64 {
        self.private_bytes
    }

    /// Returns the sizes at `time`, or `None` when nothing is known of that time. What is known a millisecond beside it counts too, because a time that comes
    /// back from the screen or from a command is rounded.
    pub(crate) fn sizes_at(&self, time: SessionTime) -> Option<AreaSizes> {
        [0.0, 1.0, -1.0].into_iter().find_map(|beside| self.sizes_exactly_at(SessionTime::from_milliseconds(time.milliseconds() + beside)))
    }

    /// Returns the sizes at `time` itself.
    fn sizes_exactly_at(&self, time: SessionTime) -> Option<AreaSizes> {
        let mut below = 0.0;
        let mut sizes = AreaSizes::default();
        for (series, size) in self.tops.iter().zip(&mut sizes.0) {
            let top = series.value_at(time)?;
            *size = nearest_whole(top - below);
            below = top;
        }
        Some(sizes)
    }

    /// Returns how high the areas reach, from below.
    pub(crate) fn tops(&self) -> impl DoubleEndedIterator<Item = (MemoryArea, &ValueSeries)> {
        MemoryArea::ALL.into_iter().zip(&self.tops)
    }

    /// Returns the highest value in `view`, with what is not managed or without it.
    pub(crate) fn highest(&self, view: &TimeView, has_unmanaged: bool) -> f64 {
        let shown = self.tops().rev().find(|(area, _)| has_unmanaged || *area != MemoryArea::Unmanaged);
        shown.map_or(0.0, |(_, series)| {
            let inside = series.extremes(series.range(Some(TimeSpan::new(view.start(), view.end()))));
            inside.map(|known| known.highest).or_else(|| series.latest()).unwrap_or_default()
        })
    }

    /// Returns whether the runtime has told the sizes of its heap. Until then the areas have only what is not managed.
    pub(crate) const fn has_heap(&self) -> bool {
        self.heap.is_some()
    }

    /// Returns whether there is any number.
    pub(crate) fn has_numbers(&self) -> bool {
        self.tops().any(|(_, series)| series.latest().is_some())
    }

    /// Returns the collections that have ended.
    pub(crate) const fn collections(&self) -> &CollectionMarks {
        &self.collections
    }

    /// Returns what stands out.
    pub(crate) const fn findings(&self) -> &MemoryFindings {
        &self.findings
    }

    /// Returns the time up to which anything is known.
    pub(crate) const fn now(&self) -> SessionTime {
        self.now
    }

    /// Returns why the operating system or the runtime tells nothing.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}

/// Returns `duration` in milliseconds.
fn milliseconds(duration: Duration) -> f64 {
    SessionTime::from(duration).milliseconds()
}

#[cfg(test)]
#[path = "../tests/unit/memory_timeline.rs"]
mod tests;
