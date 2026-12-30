//! The [`HeapTelling`] and [`ToldCollection`] types.

use std::collections::BTreeMap;

use crate::{
    HeapSnapshotError, HeapSnapshotGap, HeapSnapshotLimit, HeapSnapshotProgress, HeapSnapshotStage, ToldHeap,
    address_length::AddressLength,
    byte_cursor::ByteCursor,
    described_event::DescribedEvent,
    event_block::{TraceEvent, for_each_event},
    event_numbers::EventNumbers,
    heap_end::HeapEnd,
    heap_event::{HeapBlockKind, HeapEvent},
    heap_fields::HeapFields,
    heap_file_writer::HeapFileWriter,
    heap_snapshot_limits::HeapSnapshotLimits,
    told_heap::HeapFileSummary,
    trace_clock::TraceClock,
    trace_end::TraceEnd,
    trace_object::TraceObject,
};

/// How many kinds of event that a snapshot needs can be described. A runtime describes each once.
const MAXIMUM_KINDS: usize = 64;

/// The oldest generation, which is collected only together with all others.
const OLDEST_GENERATION: u32 = 2;
/// The reason of a collection that somebody has asked for.
const ASKED_FOR: u32 = 1;
/// The manner of a collection for which the program stands still.
const NOT_IN_BACKGROUND: u32 = 0;

/// Takes in what a .NET runtime tells of its heap, checks that nothing is missing (MEMPROF-036) or too much (MEMPROF-124), and writes it into a file.
///
/// The runtime also tells of collections that others wanted. Only a full one that was asked for and does not run in the background can be that of the snapshot,
/// and it is when it tells objects.
#[derive(Debug)]
pub(crate) struct HeapTelling {
    /// How much there can be.
    limits: HeapSnapshotLimits,
    /// The file.
    file: HeapFileWriter,
    /// The clock of the events and the length of an address, once the stream has begun.
    beginning: Option<(TraceClock, AddressLength)>,
    /// The events that count, by the numbers of their kinds.
    kinds: BTreeMap<u32, HeapEvent>,
    /// Watches the numbers of all events.
    numbers: EventNumbers,
    /// How many types were told.
    type_count: u64,
    /// When the runtime last began to stop the threads of the program, in ticks.
    suspended_at: Option<i64>,
    /// The collection that can be that of the snapshot, while it goes on and after it has ended.
    collection: Option<ToldCollection>,
}

/// The collection of a snapshot, as far as it was told.
#[derive(Debug)]
struct ToldCollection {
    /// Its number.
    number: u32,
    /// How long the file was when it started.
    file_start: u64,
    /// When the threads of the program began to stop, in ticks.
    stopped_at: i64,
    /// When it ended, in ticks.
    ended_at: Option<i64>,
    /// When the threads of the program went on, in ticks.
    resumed_at: Option<i64>,
    /// How many blocks of objects were told.
    object_blocks: u32,
    /// How many blocks of references were told.
    reference_blocks: u32,
    /// How many blocks of roots were told.
    root_blocks: u32,
    /// How many blocks of entries of weak tables were told.
    weak_pair_blocks: u32,
    /// How many objects were told.
    object_count: u64,
    /// How many references these say that they have.
    announced_references: u64,
    /// How many references were told.
    told_references: u64,
}

impl HeapTelling {
    /// Creates what writes into `file` and lets the heap have no more than `limits` say.
    pub(crate) fn new(limits: HeapSnapshotLimits, file: HeapFileWriter) -> Self {
        Self { limits, file, beginning: None, kinds: BTreeMap::new(), numbers: EventNumbers::default(), type_count: 0, suspended_at: None, collection: None }
    }

    /// Takes in the next object of the stream.
    ///
    /// # Errors
    ///
    /// Returns why there will be no snapshot.
    pub(crate) fn take(&mut self, object: &TraceObject) -> Result<(), HeapEnd> {
        match object {
            TraceObject::Beginning { clock, address_length } => {
                self.beginning = Some((*clock, AddressLength::from_bytes(*address_length)?));
                Ok(())
            }
            TraceObject::Events(block) => for_each_event(block, |event| self.take_event(&event)),
            TraceObject::Descriptions(block) => for_each_event(block, |description| self.take_description(&description)),
            TraceObject::Stacks(_) => Ok(()),
            TraceObject::SequencePoint(content) => self.numbers.take_point(content),
        }
    }

    /// Returns how far the snapshot is, or `None` as long as its collection has not begun.
    pub(crate) fn progress(&self) -> Option<HeapSnapshotProgress> {
        self.collection.as_ref().map(|collection| {
            let stage = if collection.object_blocks == 0 { HeapSnapshotStage::Collecting } else { HeapSnapshotStage::Telling };
            HeapSnapshotProgress { stage, object_count: collection.object_count }
        })
    }

    /// Returns whether the heap was told completely.
    pub(crate) fn has_ended(&self) -> bool {
        self.collection.as_ref().is_some_and(|collection| collection.ended_at.is_some())
    }

    /// Returns whether the threads of the program have gone on after the end.
    pub(crate) fn has_resumed(&self) -> bool {
        self.has_ended() && self.collection.as_ref().is_some_and(|collection| collection.resumed_at.is_some())
    }

    /// Returns the heap, once [`Self::has_ended`] holds. When it was not told that the threads have gone on, the end of the collection counts for that.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Incomplete`] when the heap was not told completely, and [`HeapSnapshotError::FileFailed`].
    pub(crate) fn finish(self) -> Result<ToldHeap, HeapSnapshotError> {
        let Self { file, beginning, collection, .. } = self;
        let incomplete = HeapSnapshotError::Incomplete { gap: HeapSnapshotGap::CollectionEnd };
        let (Some((clock, address_length)), Some(collection)) = (beginning, collection) else { return Err(incomplete) };
        let ended_at = collection.ended_at.ok_or(incomplete)?;
        let summary = HeapFileSummary {
            length: file.length(),
            start: collection.file_start,
            collection_number: collection.number,
            address_length,
            object_count: collection.object_count,
            reference_count: collection.told_references,
        };
        let standstill = clock.between(collection.stopped_at, collection.resumed_at.unwrap_or(ended_at));
        Ok(ToldHeap::new(file.finish()?, summary, standstill))
    }

    /// Takes in what the description of a kind of event says.
    fn take_description(&mut self, description: &TraceEvent<'_>) -> Result<(), HeapEnd> {
        let described = DescribedEvent::read(description)?;
        if let Some(event) = HeapEvent::from_description(&described) {
            self.kinds.insert(described.kind, event);
        } else {
            self.kinds.remove(&described.kind);
        }
        if self.kinds.len() > MAXIMUM_KINDS { Err(TraceEnd::Unreadable("it describes the same event too often").into()) } else { Ok(()) }
    }

    /// Takes in `event`, which can also be one that no snapshot needs.
    fn take_event(&mut self, event: &TraceEvent<'_>) -> Result<(), HeapEnd> {
        self.numbers.take(event.writer_id, event.number)?;
        match self.kinds.get(&event.kind).copied() {
            Some(HeapEvent::Suspending) => self.suspended_at = Some(event.ticks),
            Some(HeapEvent::Resumed) => {
                if let Some(collection) = &mut self.collection {
                    collection.take_resumed(event.ticks);
                }
            }
            Some(HeapEvent::CollectionStarted) => return self.take_start(event),
            Some(HeapEvent::CollectionEnded) => return self.take_end(event),
            Some(HeapEvent::Block(kind)) => return self.take_block(kind, event.payload),
            None => {}
        }
        Ok(())
    }

    /// Takes in the start of a collection, which counts when it can be that of the snapshot.
    fn take_start(&mut self, event: &TraceEvent<'_>) -> Result<(), HeapEnd> {
        let mut fields = ByteCursor::new(event.payload);
        let number = fields.number()?;
        let (generation, reason, manner) = (fields.number()?, fields.number()?, fields.number()?);
        if self.collection.is_none() && (generation, reason, manner) == (OLDEST_GENERATION, ASKED_FOR, NOT_IN_BACKGROUND) {
            // The events of different threads do not always arrive in the order of their times.
            let stopped_at = self.suspended_at.filter(|suspended_at| *suspended_at <= event.ticks).unwrap_or(event.ticks);
            self.collection = Some(ToldCollection::new(number, self.file.length(), stopped_at));
        }
        Ok(())
    }

    /// Takes in the end of a collection. When it is the one that counts and nothing was told in it, the next one can be that of the snapshot.
    fn take_end(&mut self, event: &TraceEvent<'_>) -> Result<(), HeapEnd> {
        let number = ByteCursor::new(event.payload).number()?;
        let Some(collection) = self.collection.as_mut().filter(|collection| collection.number == number && collection.ended_at.is_none()) else {
            return Ok(());
        };
        if collection.object_blocks == 0 {
            self.collection = None;
            return Ok(());
        }
        let (announced, told) = (collection.announced_references, collection.told_references);
        if announced != told {
            return Err(HeapEnd::incomplete(HeapSnapshotGap::ReferenceCount { announced, told }));
        }
        collection.take_end(event.ticks);
        Ok(())
    }

    /// Takes in the fields `payload` of an event that tells about the heap. Types count whenever they come, and everything else only in the collection.
    fn take_block(&mut self, kind: HeapBlockKind, payload: &[u8]) -> Result<(), HeapEnd> {
        let Some((_, address_length)) = self.beginning else { return Ok(()) };
        if self.has_ended() {
            return Ok(());
        }
        let fields = HeapFields::new(payload, address_length);
        if kind == HeapBlockKind::Types {
            self.type_count = self.type_count.saturating_add(count_of(fields.types()?.len()));
            if self.type_count > self.limits.maximum_types {
                return Err(too_many(HeapSnapshotLimit::Types));
            }
        } else {
            let Some(collection) = &mut self.collection else { return Ok(()) };
            if !collection.take_block(kind, fields, &self.limits)? {
                return Ok(());
            }
        }
        self.file.write(kind, payload)?;
        Ok(())
    }
}

impl ToldCollection {
    /// Creates the collection `number`, for which the program began to stand still at `stopped_at`, and before which the file has `file_start` bytes.
    const fn new(number: u32, file_start: u64, stopped_at: i64) -> Self {
        Self {
            number,
            file_start,
            stopped_at,
            ended_at: None,
            resumed_at: None,
            object_blocks: 0,
            reference_blocks: 0,
            root_blocks: 0,
            weak_pair_blocks: 0,
            object_count: 0,
            announced_references: 0,
            told_references: 0,
        }
    }

    /// Takes in that the threads of the program went on at `ticks`.
    fn take_resumed(&mut self, ticks: i64) {
        // Before the end is told, this can be about a collection before this one, which `take_end` finds out.
        if self.ended_at.is_none() || self.resumed_at.is_none() {
            self.resumed_at = Some(ticks);
        }
    }

    /// Takes in that the collection ended at `ticks`.
    fn take_end(&mut self, ticks: i64) {
        self.ended_at = Some(ticks);
        self.resumed_at = self.resumed_at.filter(|resumed_at| *resumed_at >= ticks);
    }

    /// Takes in an event of the kind `kind`, which is none about types, with the fields `fields`. Returns whether it belongs into the file.
    fn take_block(&mut self, kind: HeapBlockKind, fields: HeapFields<'_>, limits: &HeapSnapshotLimits) -> Result<bool, HeapEnd> {
        match kind {
            HeapBlockKind::Types => {}
            HeapBlockKind::StaticFields => {
                fields.static_fields()?;
            }
            HeapBlockKind::Generation => {
                fields.generation()?;
                // Those before the first objects are from before the collection, which has moved the objects (MEMPROF-110).
                return Ok(self.object_blocks > 0);
            }
            HeapBlockKind::Roots => {
                let (number, _) = fields.numbered_entries(kind)?;
                take_number(&mut self.root_blocks, number, HeapSnapshotGap::RootBlocks)?;
            }
            HeapBlockKind::WeakPairs => {
                let (number, _) = fields.numbered_entries(kind)?;
                take_number(&mut self.weak_pair_blocks, number, HeapSnapshotGap::WeakPairBlocks)?;
            }
            HeapBlockKind::References => {
                let (number, entries) = fields.numbered_entries(kind)?;
                take_number(&mut self.reference_blocks, number, HeapSnapshotGap::ReferenceBlocks)?;
                self.told_references = self.told_references.saturating_add(count_of(entries.len()));
            }
            HeapBlockKind::Objects => self.take_objects(fields)?,
        }
        if self.object_count > limits.maximum_objects {
            return Err(too_many(HeapSnapshotLimit::Objects));
        }
        if self.announced_references.max(self.told_references) > limits.maximum_references {
            return Err(too_many(HeapSnapshotLimit::References));
        }
        Ok(true)
    }

    /// Takes in an event about objects with the fields `fields`.
    fn take_objects(&mut self, fields: HeapFields<'_>) -> Result<(), HeapEnd> {
        let (number, entries) = fields.numbered_entries(HeapBlockKind::Objects)?;
        take_number(&mut self.object_blocks, number, HeapSnapshotGap::ObjectBlocks)?;
        self.object_count = self.object_count.saturating_add(count_of(entries.len()));
        for entry in entries {
            // More than the number can hold is more than any limit.
            self.announced_references = self.announced_references.saturating_add(fields.object(entry)?.reference_count);
        }
        Ok(())
    }
}

/// Takes in that the block `number` was told of a kind of which there were `count` so far, or returns `gap` when it is not the next one. They count from 0.
fn take_number(count: &mut u32, number: u32, gap: HeapSnapshotGap) -> Result<(), HeapEnd> {
    if number != *count {
        return Err(HeapEnd::incomplete(gap));
    }
    *count = count.wrapping_add(1);
    Ok(())
}

/// Returns `length` as a count.
fn count_of(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// Returns the end of a snapshot that has more than `limit` allows.
const fn too_many(limit: HeapSnapshotLimit) -> HeapEnd {
    HeapEnd::Failed(HeapSnapshotError::LimitExceeded { limit })
}

#[cfg(test)]
#[path = "../tests/unit/heap_telling.rs"]
mod tests;
