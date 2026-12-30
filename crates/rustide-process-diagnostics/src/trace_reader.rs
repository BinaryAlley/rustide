//! The [`TraceReader`], [`StartedCollection`] and [`RaisedException`] types.

use std::{collections::BTreeSet, mem, time::Duration};

use crate::{
    CollectedGeneration, HeapFact,
    byte_cursor::ByteCursor,
    described_event::DescribedEvent,
    event_block::{TraceEvent, for_each_event},
    heap_facts_reader::HeapFactsReader,
    trace_clock::TraceClock,
    trace_end::TraceEnd,
    trace_object::TraceObject,
    trace_object_reader::TraceObjectReader,
};

/// How many characters of a text of an exception are kept.
pub(crate) const MAXIMUM_TEXT_LENGTH: usize = 1_000;

/// How many kinds of event may be described as the start of a garbage collection, and as many as an exception. A runtime describes one of each.
pub(crate) const MAXIMUM_KINDS: usize = 64;

/// The number of the event that says that a garbage collection starts.
const COLLECTION_START: u32 = 1;
/// The first version of that event that has the generation.
const FIRST_VERSION_WITH_GENERATION: u32 = 1;
/// The number of the event that says that an exception is thrown.
const EXCEPTION_THROWN: u32 = 80;
/// The first version of that event that has the type and the message.
const FIRST_VERSION_WITH_TYPE: u32 = 1;

/// The start of a garbage collection, as a runtime tells of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StartedCollection {
    /// How long after the start of the stream it was.
    pub(crate) since_start: Duration,
    /// Which collection of the program it is.
    pub(crate) number: u32,
    /// The generation that it collects.
    pub(crate) generation: CollectedGeneration,
}

/// An exception that is thrown, as a runtime tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RaisedException {
    /// How long after the start of the stream it was.
    pub(crate) since_start: Duration,
    /// The number of the thread that throws it.
    pub(crate) thread_id: u64,
    /// The full name of its type.
    pub(crate) type_name: String,
    /// Its message.
    pub(crate) message: String,
}

/// Reads the stream of events that a .NET runtime sends, in the documented format "nettrace", and picks the garbage collections and the exceptions out of it.
///
/// The stream can come from any program, so nothing in it is believed, as [`TraceObjectReader`] describes it.
#[derive(Debug)]
pub(crate) struct TraceReader<Source> {
    /// Takes the stream apart.
    objects: TraceObjectReader<Source>,
    /// The clock of the events, once the first object was read.
    clock: Option<TraceClock>,
    /// The numbers of the kinds of event that are the start of a garbage collection.
    collection_kinds: BTreeSet<u32>,
    /// The numbers of the kinds of event that are an exception.
    exception_kinds: BTreeSet<u32>,
    /// The exceptions that were read and not taken yet.
    exceptions: Vec<RaisedException>,
    /// What picks out what is told of the heap, for whoever wants to know that.
    heap: Option<HeapFactsReader>,
}

impl<Source: FnMut(&mut [u8]) -> Result<usize, TraceEnd>> TraceReader<Source> {
    /// Creates a reader of the stream whose bytes come from `source`.
    pub(crate) fn new(source: Source) -> Self {
        Self {
            objects: TraceObjectReader::new(source),
            clock: None,
            collection_kinds: BTreeSet::new(),
            exception_kinds: BTreeSet::new(),
            exceptions: Vec::new(),
            heap: None,
        }
    }

    /// Lets the reader also pick what the runtime tells about its heap, for [`Self::take_heap_facts`].
    pub(crate) fn telling_heap(self) -> Self {
        Self { heap: Some(HeapFactsReader::default()), ..self }
    }

    /// Returns what the objects that were read since the last call tell of the heap, each with how long after the start of the stream it was.
    pub(crate) fn take_heap_facts(&mut self) -> Vec<(Duration, HeapFact)> {
        self.heap.as_mut().map_or_default(HeapFactsReader::take)
    }

    /// Returns the exceptions in the objects that were read since the last call.
    pub(crate) fn take_exceptions(&mut self) -> Vec<RaisedException> {
        mem::take(&mut self.exceptions)
    }

    /// Reads the next object of the stream and returns the garbage collections in it. Most objects have none. The exceptions in it are there for
    /// [`Self::take_exceptions`].
    ///
    /// # Errors
    ///
    /// Returns why the stream has ended: [`TraceEnd::Finished`] after the last object, [`TraceEnd::Unreadable`] when it is not as the format describes it, and
    /// what the source of the bytes returns.
    pub(crate) fn next_object(&mut self) -> Result<Vec<StartedCollection>, TraceEnd> {
        match self.objects.next_object()? {
            TraceObject::Beginning { clock, .. } => {
                self.clock = Some(clock);
                Ok(Vec::new())
            }
            TraceObject::Events(block) => self.clock.map_or(Ok(Vec::new()), |clock| self.events_in(&block, clock)),
            TraceObject::Descriptions(block) => self.take_descriptions(&block).map(|()| Vec::new()),
            TraceObject::Stacks(_) | TraceObject::SequencePoint(_) => Ok(Vec::new()),
        }
    }

    /// Takes in which kinds of event the content of a block describes.
    fn take_descriptions(&mut self, block: &[u8]) -> Result<(), TraceEnd> {
        for_each_event(block, |description| {
            let described = DescribedEvent::read(&description)?;
            if let Some(heap) = &mut self.heap {
                heap.describe(described)?;
            }
            let DescribedEvent { kind, event, version, .. } = described;
            let wanted = [
                (&mut self.collection_kinds, COLLECTION_START, FIRST_VERSION_WITH_GENERATION),
                (&mut self.exception_kinds, EXCEPTION_THROWN, FIRST_VERSION_WITH_TYPE),
            ];
            for (kinds, wanted_event, first_version) in wanted {
                if event == Some(wanted_event) && version >= first_version {
                    kinds.insert(kind);
                } else {
                    kinds.remove(&kind);
                }
                if kinds.len() > MAXIMUM_KINDS {
                    return Err(TraceEnd::Unreadable("it describes the same event too often"));
                }
            }
            Ok(())
        })
    }

    /// Returns the garbage collections in the content of a block, and keeps the exceptions in it, with times of `clock`.
    fn events_in(&mut self, block: &[u8], clock: TraceClock) -> Result<Vec<StartedCollection>, TraceEnd> {
        let mut collections = Vec::new();
        for_each_event(block, |event| {
            if self.collection_kinds.contains(&event.kind) {
                collections.push(started_collection(&event, clock)?);
            } else if self.exception_kinds.contains(&event.kind) {
                self.exceptions.push(raised_exception(&event, clock)?);
            }
            if let Some(heap) = &mut self.heap {
                heap.read(event.kind, clock.since_start(event.ticks), event.payload)?;
            }
            Ok(())
        })?;
        Ok(collections)
    }
}

/// Returns the garbage collection whose start `event` is, with a time of `clock`.
fn started_collection(event: &TraceEvent<'_>, clock: TraceClock) -> Result<StartedCollection, TraceEnd> {
    let mut fields = ByteCursor::new(event.payload);
    let number = fields.number()?;
    let generation = CollectedGeneration::from_number(fields.number()?).ok_or(TraceEnd::Unreadable("it names a generation that does not exist"))?;
    Ok(StartedCollection { since_start: clock.since_start(event.ticks), number, generation })
}

/// Returns the exception that `event` tells of, with a time of `clock`.
fn raised_exception(event: &TraceEvent<'_>, clock: TraceClock) -> Result<RaisedException, TraceEnd> {
    let mut fields = ByteCursor::new(event.payload);
    // Collected anew, so that only what is kept takes memory.
    let beginning = |text: String| text.chars().take(MAXIMUM_TEXT_LENGTH).collect();
    let (type_name, message) = (beginning(fields.text()?), beginning(fields.text()?));
    Ok(RaisedException { since_start: clock.since_start(event.ticks), thread_id: event.thread_id, type_name, message })
}

#[cfg(test)]
use crate::trace_object_reader::MAXIMUM_BLOCK_SIZE;

#[cfg(test)]
#[path = "../tests/unit/trace_reader.rs"]
mod tests;
