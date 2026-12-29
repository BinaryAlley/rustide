//! The [`ShownOverview`], [`OverviewFigures`], [`RingPart`] and [`WaitingObjects`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{AnalysisProgress, FillSlice, GenerationFill, HeapGeneration, ObjectNumber, TypeNumber, TypeTotal};
use rustide_workspace::{KeptHeap, MemoryQueryError, WantedSet};
use serde_json::{Value, json};

use crate::{
    background_work::BackgroundWork,
    content_findings::{ContentFinding, ContentFindings, FoundObjects},
    profiled_session::sentence,
    table_rows::generation_name,
    type_text::TypeText,
};

/// How many parts each ring names, and how many objects a finding (MEMPROF-066, MEMPROF-067).
const PART_COUNT: usize = 5;

/// The first view of a snapshot, whose figures are worked out in the background (MEMPROF-065).
#[derive(Debug)]
pub(crate) struct ShownOverview {
    /// The heap.
    heap: KeptHeap,
    /// The figures that were worked out last.
    figures: Option<Arc<OverviewFigures>>,
    /// Whether the heap knows more than they say.
    is_stale: bool,
    /// The work on them.
    work: Option<BackgroundWork>,
    /// Why they could not be worked out.
    problem: Option<String>,
    /// What stands out in the texts and values, which takes much longer than the figures and so comes after them.
    contents: Option<Arc<ContentFindings>>,
    /// The work on that, and how far it is.
    contents_work: Option<(BackgroundWork, Arc<AnalysisProgress>)>,
    /// Why that could not be worked out.
    contents_problem: Option<String>,
}

/// What the overview says of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OverviewFigures {
    /// The types with the most bytes.
    pub(crate) largest_types: Vec<RingPart>,
    /// How many bytes all objects have.
    pub(crate) total: TypeTotal,
    /// What keeps the most, and how much is held at all, once the retained sizes are known.
    pub(crate) largest_retained: Option<(Vec<RingPart>, u64)>,
    /// What only the queue of finalizers holds, once that is known.
    pub(crate) waiting: Option<WaitingObjects>,
    /// How many objects cannot move, once the roots are known.
    pub(crate) pinned: Option<TypeTotal>,
    /// How many objects nothing holds, which only a snapshot from a dump has (MEMPROF-105).
    pub(crate) not_held: Option<TypeTotal>,
    /// How full each part of the heap is.
    pub(crate) fills: Vec<GenerationFill>,
}

/// A part of a ring: the objects of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RingPart {
    /// The type.
    pub(crate) number: TypeNumber,
    /// How it is written.
    pub(crate) name: TypeText,
    /// How many of its objects are meant.
    pub(crate) object_count: u64,
    /// How large the part is.
    pub(crate) bytes: u64,
}

/// What only the queue of finalizers holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WaitingObjects {
    /// How many there are, and their size.
    pub(crate) total: TypeTotal,
    /// Those that retain the most.
    pub(crate) largest: Vec<ObjectNumber>,
}

impl RingPart {
    /// Returns its name, with the number of its objects when they stand for a group.
    pub(crate) fn group_text(&self) -> String {
        if self.object_count == 1 {
            return self.name.name.clone();
        }
        self.name.clone().with_count(usize::try_from(self.object_count).unwrap_or(usize::MAX)).name
    }

    /// Returns it as state.
    fn state(&self) -> Value {
        json!({ "row": format!("type-{}", self.number.get()), "name": self.name.name, "full-name": self.name.full_name, "objects": self.object_count, "bytes": self.bytes })
    }
}

/// Returns the parts with the most bytes among `totals`, which are those of the types of `heap` by their numbers.
fn largest_parts(heap: &KeptHeap, totals: &[TypeTotal]) -> Vec<RingPart> {
    let mut sorted: Vec<(u64, u32)> = totals.iter().zip(0_u32..).filter(|(total, _)| total.bytes > 0).map(|(total, number)| (total.bytes, number)).collect();
    sorted.sort_unstable_by(|(left, left_number), (right, right_number)| right.cmp(left).then(left_number.cmp(right_number)));
    let part = |(bytes, number): (u64, u32)| {
        let object_count = crate::row_order::numbered(totals, number).map_or(0, |total| total.object_count);
        RingPart { number: TypeNumber::new(number), name: TypeText::of(heap, TypeNumber::new(number)), object_count, bytes }
    };
    sorted.into_iter().take(PART_COUNT).map(part).collect()
}

impl OverviewFigures {
    /// Works out the figures of `heap`, as far as it knows what they need. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory.
    pub(crate) fn work_out(heap: &KeptHeap, progress: &AnalysisProgress) -> Result<Self, MemoryQueryError> {
        let has_sizes = heap.type_retained_sizes().is_some();
        let largest_retained = if has_sizes {
            let outermost = heap.outermost_by_type(progress)?;
            Some((largest_parts(heap, &outermost), TypeTotal::sum(&outermost).bytes))
        } else {
            None
        };
        let waiting = if has_sizes {
            let chosen = heap.choose(&WantedSet::WaitingForFinalizer, progress)?;
            Some(WaitingObjects { total: chosen.total, largest: heap.largest_of(&chosen.set, PART_COUNT, progress)? })
        } else {
            None
        };
        let pinned = if heap.has_links() { Some(heap.choose(&WantedSet::Pinned, progress)?.total) } else { None };
        let not_held = if heap.has_contents() && heap.has_links() { Some(heap.choose(&WantedSet::NotHeld, progress)?.total) } else { None };
        let fills = heap.fill(progress)?;
        Ok(Self { largest_types: largest_parts(heap, heap.type_totals()), total: heap.total(), largest_retained, waiting, pinned, not_held, fills })
    }

    /// Returns the parts of the heap that have a row: all but the youngest, which a full collection has nearly emptied, and what is outside of all.
    pub(crate) fn shown_fills(&self) -> impl Iterator<Item = &GenerationFill> {
        self.fills.iter().filter(|fill| !matches!(fill.generation, HeapGeneration::Generation0 | HeapGeneration::Other))
    }

    /// Returns them as state, with the objects of `heap`.
    fn state(&self, heap: &KeptHeap) -> Value {
        let ring = |parts: &[RingPart], whole: u64| json!({ "bytes": whole, "parts": parts.iter().map(RingPart::state).collect::<Vec<_>>() });
        let object = |number: &ObjectNumber| {
            json!({
                "row": format!("object-{}", number.get()),
                "type": heap.type_of(*number).map(|kind| TypeText::of(heap, kind).full_name),
                "retained-bytes": heap.retained_size_of(*number),
            })
        };
        let fill = |known: &GenerationFill| {
            json!({
                "generation": generation_name(known.generation),
                "stretches": known.stretch_count,
                "totalBytes": known.total_bytes,
                "pinnedBytes": known.pinned.bytes,
                "usedBytes": known.used.bytes,
                "freeBytes": known.free_bytes(),
            })
        };
        json!({
            "largestTypes": ring(&self.largest_types, self.total.bytes),
            "largestRetained": self.largest_retained.as_ref().map(|(parts, whole)| ring(parts, *whole)),
            "waitingForFinalizer": self.waiting.as_ref().map(|waiting| json!({
                "objects": waiting.total.object_count,
                "bytes": waiting.total.bytes,
                "largest": waiting.largest.iter().map(object).collect::<Vec<_>>(),
            })),
            "pinnedObjects": self.pinned.map(|total| total.object_count),
            "objectsThatNothingHolds": self.not_held.map(|total| total.object_count),
            "heap": self.shown_fills().map(fill).collect::<Vec<_>>(),
        })
    }
}

/// Returns the pieces of a bar that shows `slices`: each piece has its share of the whole and says whether it is used, pinned or free, in this order in each
/// slice.
pub(crate) fn bar_pieces(slices: &[FillSlice]) -> Vec<(u64, FillPiece)> {
    let mut pieces: Vec<(u64, FillPiece)> = Vec::new();
    for slice in slices {
        for (bytes, piece) in [(slice.used, FillPiece::Used), (slice.pinned, FillPiece::Pinned), (slice.free, FillPiece::Free)] {
            match pieces.last_mut() {
                _ if bytes == 0 => {}
                Some((length, last)) if *last == piece => *length = length.saturating_add(bytes),
                _ => pieces.push((bytes, piece)),
            }
        }
    }
    pieces
}

/// What a piece of the bar of a part of the heap is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FillPiece {
    /// Objects that can move.
    Used,
    /// Objects that cannot.
    Pinned,
    /// Nothing.
    Free,
}

impl ShownOverview {
    /// Creates the overview of `heap`, whose figures are not worked out yet.
    pub(crate) const fn new(heap: KeptHeap) -> Self {
        Self { heap, figures: None, is_stale: true, work: None, problem: None, contents: None, contents_work: None, contents_problem: None }
    }

    /// Takes the heap as it is now, `heap`.
    pub(crate) fn take_heap(&mut self, heap: &KeptHeap) {
        let has_links = heap.has_links() && !self.heap.has_links();
        if has_links || (heap.type_retained_sizes().is_some() && self.heap.type_retained_sizes().is_none()) {
            self.heap = heap.clone();
            self.is_stale = true;
        }
    }

    /// Returns the heap.
    pub(crate) const fn heap(&self) -> &KeptHeap {
        &self.heap
    }

    /// Returns the figures that were worked out last.
    pub(crate) fn figures(&self) -> Option<&OverviewFigures> {
        self.figures.as_deref()
    }

    /// Returns whether figures have to be worked out now.
    pub(crate) const fn needs_work(&self) -> bool {
        self.is_stale
    }

    /// Ends the work on them, because the overview is not to be seen for now.
    pub(crate) fn rest(&mut self) {
        self.is_stale |= self.work.take().is_some();
        self.contents_work = None;
    }

    /// Returns whether the texts and values have to be looked through now: the figures are there, and the heap can tell more than is known.
    pub(crate) fn needs_contents(&self) -> bool {
        let is_free = self.contents_work.is_none() && self.contents_problem.is_none() && self.figures.is_some() && self.heap.has_contents();
        let is_missing = self.contents.as_ref().is_none_or(|found| found.handlers.is_none() && self.heap.type_retained_sizes().is_some());
        is_free && is_missing
    }

    /// Returns what stands out in the texts and values, once it is known.
    pub(crate) fn contents(&self) -> Option<&Arc<ContentFindings>> {
        self.contents.as_ref()
    }

    /// Returns why that could not be worked out.
    pub(crate) fn contents_problem(&self) -> Option<&str> {
        self.contents_problem.as_deref()
    }

    /// Returns how far the present step of the work on that is, in percent.
    pub(crate) fn contents_percent(&self) -> Option<u64> {
        let (_, progress) = self.contents_work.as_ref()?;
        progress.done().saturating_mul(100).checked_div(progress.total())
    }

    /// Takes note of the `work` on that, which `progress` follows.
    pub(crate) fn begin_contents(&mut self, work: BackgroundWork, progress: Arc<AnalysisProgress>) {
        self.contents_work = Some((work, progress));
    }

    /// Takes what was found in the texts and values.
    pub(crate) fn finish_contents(&mut self, found: Result<ContentFindings, MemoryQueryError>) {
        self.contents_work = None;
        match found {
            Ok(findings) => self.contents = Some(Arc::new(findings)),
            Err(error) => self.contents_problem = Some(sentence(&error)),
        }
    }

    /// Returns the objects of `finding`.
    ///
    /// # Errors
    ///
    /// Returns that the snapshot has no contents, or that they are not looked through yet.
    pub(crate) fn objects_of(&self, finding: ContentFinding) -> Result<FoundObjects, String> {
        if !self.heap.has_contents() {
            return Err("The snapshot has no texts and values. Take Snapshot with Contents takes one that has them.".to_owned());
        }
        self.contents.as_ref().ok_or("The texts and values of the snapshot are still being looked through.")?.objects_of(finding)
    }

    /// Takes note of the `work` on them, which ends any before it.
    pub(crate) fn begin(&mut self, work: BackgroundWork) {
        (self.work, self.is_stale, self.problem) = (Some(work), false, None);
    }

    /// Takes what was worked out.
    pub(crate) fn finish(&mut self, found: Result<OverviewFigures, MemoryQueryError>) {
        self.work = None;
        match found {
            Ok(figures) => self.figures = Some(Arc::new(figures)),
            Err(error) => self.problem = Some(sentence(&error)),
        }
    }

    /// Returns the text in place of the figures.
    pub(crate) fn message(&self) -> Option<&str> {
        match (&self.figures, &self.problem) {
            (Some(_), _) => None,
            (None, Some(problem)) => Some(problem),
            (None, None) => Some("The figures of the snapshot are being worked out..."),
        }
    }

    /// Returns what a person sees of it (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let is_working = self.work.is_some() || self.is_stale;
        json!({
            "isWorking": is_working,
            "message": self.message(),
            "figures": self.figures().map(|figures| figures.state(&self.heap)),
            "contents": {
                "isWorking": self.contents_work.is_some(),
                "message": self.contents_problem(),
                "findings": self.contents.as_ref().map(|found| found.state(&self.heap)),
            },
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/shown_overview.rs"]
mod tests;
