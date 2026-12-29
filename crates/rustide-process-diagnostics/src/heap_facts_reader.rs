//! The [`HeapFactsReader`] type.

use std::{collections::BTreeMap, mem, time::Duration};

use crate::{EndedCollection, HeapFact, HeapSizes, byte_cursor::ByteCursor, described_event::DescribedEvent, trace_end::TraceEnd};

/// How many kinds of event that tell of the heap may be described. A runtime describes one of each.
const MAXIMUM_KINDS: usize = 64;

/// How many collections can run at the same time at most. A runtime has two: one in the background and one that interrupts it.
const MAXIMUM_RUNNING: usize = 8;

/// The number of the event that says that a garbage collection starts.
const COLLECTION_START: u32 = 1;
/// The number of the event that says that one has ended.
const COLLECTION_END: u32 = 2;
/// The number of the event that tells the sizes of the heap after one.
const HEAP_SIZES: u32 = 4;

/// The kind of a collection during which the program runs on, as the event of its start names it.
const BACKGROUND: u32 = 1;

/// How many bytes stand between the sizes of the large and of the pinned objects: what a collection has finalized, three numbers of objects and the number of
/// the runtime.
const BYTES_BEFORE_PINNED: usize = 30;

/// What an event tells of the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeapEvent {
    /// A collection starts.
    Start,
    /// A collection has ended.
    End,
    /// The sizes of the heap, in this version of the event.
    Sizes(u32),
    /// A counter of the runtime.
    Counter,
}

/// A collection that runs.
#[derive(Debug, Clone, Copy)]
struct RunningCollection {
    /// Which collection of the program it is.
    number: u32,
    /// How long after the start of the stream it began.
    since_start: Duration,
    /// Whether the program runs on during it.
    is_background: bool,
}

/// Picks what a runtime tells about its heap out of its events (MEMPROF-023). Sizes that cannot be true and ends without a start are left out.
#[derive(Debug, Default)]
pub(crate) struct HeapFactsReader {
    /// The numbers of the kinds of event that tell of the heap.
    kinds: BTreeMap<u32, HeapEvent>,
    /// The collections that have not ended.
    running: Vec<RunningCollection>,
    /// The sizes by the counters so far.
    counted: HeapSizes,
    /// What was read and not taken yet, each with how long after the start of the stream it was.
    facts: Vec<(Duration, HeapFact)>,
}

impl HeapFactsReader {
    /// Returns what was read since the last call, each with how long after the start of the stream it was.
    pub(crate) fn take(&mut self) -> Vec<(Duration, HeapFact)> {
        mem::take(&mut self.facts)
    }

    /// Takes in what `described` says about a kind of event.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when too many kinds tell of the heap.
    pub(crate) fn describe(&mut self, described: DescribedEvent) -> Result<(), TraceEnd> {
        let found = match described.event {
            _ if described.is_counter => Some(HeapEvent::Counter),
            Some(COLLECTION_START) if described.version >= 1 => Some(HeapEvent::Start),
            Some(COLLECTION_END) if described.version >= 1 => Some(HeapEvent::End),
            Some(HEAP_SIZES) if described.version >= 1 => Some(HeapEvent::Sizes(described.version)),
            Some(_) | None => None,
        };
        match found {
            Some(event) => self.kinds.insert(described.kind, event),
            None => self.kinds.remove(&described.kind),
        };
        if self.kinds.len() > MAXIMUM_KINDS { Err(TraceEnd::Unreadable("it describes the same event too often")) } else { Ok(()) }
    }

    /// Takes in the event of the kind `kind` with the fields `payload`, `since_start` after the start of the stream. One that tells nothing of the heap is
    /// ignored.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when a field is missing.
    pub(crate) fn read(&mut self, kind: u32, since_start: Duration, payload: &[u8]) -> Result<(), TraceEnd> {
        let mut fields = ByteCursor::new(payload);
        let fact = match self.kinds.get(&kind).copied() {
            None => None,
            Some(HeapEvent::Start) => {
                let number = fields.number()?;
                // The generation and the reason.
                fields.long()?;
                self.start(RunningCollection { number, since_start, is_background: fields.number()? == BACKGROUND });
                None
            }
            Some(HeapEvent::End) => self.end(fields.number()?, since_start),
            Some(HeapEvent::Sizes(version)) => Some(heap_sizes(&mut fields, version)?).filter(|sizes| sizes.is_plausible()).map(HeapFact::Measured),
            Some(HeapEvent::Counter) => self.count(&mut fields)?,
        };
        self.facts.extend(fact.map(|told| (since_start, told)));
        Ok(())
    }

    /// Takes note that `collection` runs. When more run than can be, the oldest has ended without a word.
    fn start(&mut self, collection: RunningCollection) {
        self.running.retain(|other| other.number != collection.number);
        if self.running.len() >= MAXIMUM_RUNNING {
            self.running.remove(0);
        }
        self.running.push(collection);
    }

    /// Returns how the collection `number` went, which has ended `since_start` after the start of the stream, if its start was told.
    fn end(&mut self, number: u32, since_start: Duration) -> Option<HeapFact> {
        let place = self.running.iter().position(|collection| collection.number == number)?;
        let collection = self.running.remove(place);
        let took = since_start.saturating_sub(collection.since_start);
        Some(HeapFact::Ended(EndedCollection { number, took, is_background: collection.is_background }))
    }

    /// Returns what the counter in `fields` says of the heap, if it is one of those that do.
    fn count(&mut self, fields: &mut ByteCursor<'_>) -> Result<Option<HeapFact>, TraceEnd> {
        let name = fields.text()?;
        if name == "alloc-rate" {
            // The name to show and the time that the rate is for.
            fields.text()?;
            fields.text()?;
            return Ok(whole_bytes(f64::from_bits(fields.long()?)).map(HeapFact::Allocated));
        }
        let [zero, one, two] = &mut self.counted.generations;
        let size = match name.as_str() {
            "gen-0-size" => zero,
            "gen-1-size" => one,
            "gen-2-size" => two,
            "loh-size" => &mut self.counted.large,
            "poh-size" => &mut self.counted.pinned,
            _ => return Ok(None),
        };
        // The name to show.
        fields.text()?;
        let Some(bytes) = whole_bytes(f64::from_bits(fields.long()?)) else { return Ok(None) };
        *size = bytes;
        Ok(Some(HeapFact::Counted(self.counted)))
    }
}

/// Reads the sizes of the heap from the `fields` of the event with that, which has `version`.
fn heap_sizes(fields: &mut ByteCursor<'_>, version: u32) -> Result<HeapSizes, TraceEnd> {
    let mut size = || {
        let bytes = fields.long()?;
        // How much of it a collection has moved to an older generation.
        fields.long().map(|_| bytes)
    };
    let (generations, large) = ([size()?, size()?, size()?], size()?);
    let pinned = if version >= 2 {
        fields.bytes(BYTES_BEFORE_PINNED)?;
        fields.long()?
    } else {
        0
    };
    Ok(HeapSizes { generations, large, pinned })
}

/// Returns `number` as a number of bytes, if it can be one.
fn whole_bytes(number: f64) -> Option<u64> {
    // A duration has the only conversion of the standard library that neither wraps nor needs a cast.
    let bytes = Duration::try_from_secs_f64(number).ok()?.as_secs();
    let sizes = HeapSizes { large: bytes, ..HeapSizes::default() };
    sizes.is_plausible().then_some(bytes)
}

#[cfg(test)]
#[path = "../tests/unit/heap_facts_reader.rs"]
mod tests;
