//! The [`TraceReader`] and [`StartedCollection`] types.

use std::{collections::BTreeSet, mem, time::Duration};

use crate::{
    CollectedGeneration,
    byte_cursor::ByteCursor,
    event_block::{TraceEvent, for_each_event},
    trace_clock::TraceClock,
    trace_end::TraceEnd,
};

/// The largest block that is read, in bytes. A runtime makes blocks of about 100 kB.
pub(crate) const MAXIMUM_BLOCK_SIZE: usize = 4 * 1024 * 1024;

/// How many kinds of event may be described as the start of a garbage collection. A runtime describes one.
pub(crate) const MAXIMUM_KINDS: usize = 64;

/// What every stream begins with: the name of the format, and the length and the name of the form in which its objects are written.
const BEGINNING: &[u8] = b"Nettrace\x14\0\0\0!FastSerialization.1";

/// The byte in the place of a next object that says that there is none.
const NO_OBJECT: u8 = 1;
/// The bytes before the type of an object: an object begins, its type begins, and the type has no type itself.
const OBJECT_START: [u8; 2] = [5, 1];
/// The byte before an object.
const OBJECT_BEGINS: u8 = 5;
/// The byte behind an object and behind its type.
const OBJECT_ENDS: u8 = 6;

/// The version of the first object, which tells about the whole stream, that Rustide can read.
const TRACE_VERSION: u32 = 4;
/// The version of all other objects that Rustide can read.
const BLOCK_VERSION: u32 = 2;
/// The length of the longest name of a type of object, with some room.
const LONGEST_NAME: usize = 64;
/// The length of the first object.
const TRACE_LENGTH: usize = 48;
/// How many bytes of the first object, a date, stand before the clock.
const DATE_LENGTH: usize = 16;
/// The content of a block begins at a multiple of this many bytes from the start of the stream.
const ALIGNMENT: usize = 4;
/// How many bytes are asked for at a time.
const PIECE_LENGTH: usize = 8 * 1024;

/// The provider of the runtime's own events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";
/// The number of the event that says that a garbage collection starts.
const COLLECTION_START: u32 = 1;
/// The first version of that event that has the generation.
const FIRST_VERSION_WITH_GENERATION: u32 = 1;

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

/// Reads the stream of events that a .NET runtime sends, in the documented format "nettrace", and picks the garbage collections out of it.
///
/// The stream can come from any program, so nothing in it is believed: every length is checked before it is used, no more than one block is held in memory, and
/// memory is only taken for bytes that have really arrived.
#[derive(Debug)]
pub(crate) struct TraceReader<Source> {
    /// Fills a buffer with the next bytes and returns how many there were, or why there are none.
    source: Source,
    /// What has arrived and was not read yet.
    arrived: Vec<u8>,
    /// How far the place that is read next lies behind a multiple of [`ALIGNMENT`].
    misalignment: usize,
    /// The clock of the events, once the first object was read.
    clock: Option<TraceClock>,
    /// The numbers of the kinds of event that are the start of a garbage collection.
    collection_kinds: BTreeSet<u32>,
}

impl<Source: FnMut(&mut [u8]) -> Result<usize, TraceEnd>> TraceReader<Source> {
    /// Creates a reader of the stream whose bytes come from `source`.
    pub(crate) const fn new(source: Source) -> Self {
        Self { source, arrived: Vec::new(), misalignment: 0, clock: None, collection_kinds: BTreeSet::new() }
    }

    /// Reads the next object of the stream and returns the garbage collections in it. Most objects have none.
    ///
    /// # Errors
    ///
    /// Returns why the stream has ended: [`TraceEnd::Finished`] after the last object, [`TraceEnd::Unreadable`] when it is not as the format describes it, and
    /// what the source of the bytes returns.
    pub(crate) fn next_object(&mut self) -> Result<Vec<StartedCollection>, TraceEnd> {
        let Some(clock) = self.clock else {
            self.clock = Some(self.read_beginning()?);
            return Ok(Vec::new());
        };
        match self.read_byte()? {
            NO_OBJECT => return Err(TraceEnd::Finished),
            OBJECT_BEGINS => {}
            _ => return Err(TraceEnd::Unreadable("an object does not begin where it should")),
        }
        let name = self.read_type(BLOCK_VERSION)?;
        let size = self.read_length(MAXIMUM_BLOCK_SIZE)?;
        self.read((ALIGNMENT - self.misalignment) % ALIGNMENT)?;
        let block = self.read(size)?;
        self.read_end()?;
        match name.as_slice() {
            b"EventBlock" => self.collections_in(&block, clock),
            b"MetadataBlock" => self.take_descriptions(&block).map(|()| Vec::new()),
            // The stacks of calls, and the places at which the runtime has written everything up to a time.
            b"StackBlock" | b"SPBlock" => Ok(Vec::new()),
            _ => Err(TraceEnd::Unreadable("it has an unknown object")),
        }
    }

    /// Reads up to the end of the first object and returns the clock of the events.
    fn read_beginning(&mut self) -> Result<TraceClock, TraceEnd> {
        if self.read(BEGINNING.len())? != BEGINNING || self.read_byte()? != OBJECT_BEGINS || self.read_type(TRACE_VERSION)? != b"Trace" {
            return Err(TraceEnd::Unreadable("it does not begin as it should"));
        }
        let trace = self.read(TRACE_LENGTH)?;
        self.read_end()?;
        let mut fields = ByteCursor::new(&trace);
        fields.bytes(DATE_LENGTH)?;
        TraceClock::new(fields.long()?.cast_signed(), fields.long()?.cast_signed())
    }

    /// Reads the type of an object and returns its name.
    fn read_type(&mut self, version: u32) -> Result<Vec<u8>, TraceEnd> {
        if self.read(OBJECT_START.len())? != OBJECT_START {
            return Err(TraceEnd::Unreadable("an object has no type"));
        }
        let versions = self.read(8)?;
        let mut fields = ByteCursor::new(&versions);
        fields.number()?;
        if fields.number()? > version {
            return Err(TraceEnd::Unreadable("its format is newer than Rustide knows"));
        }
        let length = self.read_length(LONGEST_NAME)?;
        let name = self.read(length)?;
        self.read_end()?;
        Ok(name)
    }

    /// Reads the byte that ends an object or its type.
    fn read_end(&mut self) -> Result<(), TraceEnd> {
        if self.read_byte()? == OBJECT_ENDS { Ok(()) } else { Err(TraceEnd::Unreadable("an object does not end where it should")) }
    }

    /// Reads a length of at most `maximum`.
    fn read_length(&mut self, maximum: usize) -> Result<usize, TraceEnd> {
        let bytes = self.read(4)?;
        // A negative length is a very large one here.
        let length = usize::try_from(ByteCursor::new(&bytes).number()?).unwrap_or(usize::MAX);
        if length <= maximum { Ok(length) } else { Err(TraceEnd::Unreadable("a part of it is too large")) }
    }

    /// Reads one byte.
    fn read_byte(&mut self) -> Result<u8, TraceEnd> {
        let bytes = self.read(1)?;
        ByteCursor::new(&bytes).byte()
    }

    /// Reads `count` bytes, and waits for them.
    fn read(&mut self, count: usize) -> Result<Vec<u8>, TraceEnd> {
        while self.arrived.len() < count {
            let mut piece = [0; PIECE_LENGTH];
            let length = (self.source)(&mut piece)?;
            self.arrived.extend(piece.iter().take(length));
        }
        let later = self.arrived.split_off(count);
        self.misalignment = (self.misalignment + count) % ALIGNMENT;
        Ok(mem::replace(&mut self.arrived, later))
    }

    /// Takes in which kinds of event the content of a block describes.
    fn take_descriptions(&mut self, block: &[u8]) -> Result<(), TraceEnd> {
        for_each_event(block, |description| {
            let mut fields = ByteCursor::new(description.payload);
            let kind = fields.number()?;
            if is_collection_start(&mut fields)? {
                self.collection_kinds.insert(kind);
            } else {
                self.collection_kinds.remove(&kind);
            }
            if self.collection_kinds.len() <= MAXIMUM_KINDS { Ok(()) } else { Err(TraceEnd::Unreadable("it describes the same event too often")) }
        })
    }

    /// Returns the garbage collections in the content of a block, with times of `clock`.
    fn collections_in(&self, block: &[u8], clock: TraceClock) -> Result<Vec<StartedCollection>, TraceEnd> {
        let mut collections = Vec::new();
        for_each_event(block, |event| {
            if self.collection_kinds.contains(&event.kind) {
                collections.push(started_collection(&event, clock)?);
            }
            Ok(())
        })?;
        Ok(collections)
    }
}

/// Returns whether a description of an event, whose fields behind the number of its kind are `fields`, is that of the start of a garbage collection.
fn is_collection_start(fields: &mut ByteCursor<'_>) -> Result<bool, TraceEnd> {
    let provider = fields.text()?;
    let event = fields.number()?;
    fields.text()?;
    // The keywords that the event belongs to.
    fields.long()?;
    let version = fields.number()?;
    Ok(provider == RUNTIME_PROVIDER && event == COLLECTION_START && version >= FIRST_VERSION_WITH_GENERATION)
}

/// Returns the garbage collection whose start `event` is, with a time of `clock`.
fn started_collection(event: &TraceEvent<'_>, clock: TraceClock) -> Result<StartedCollection, TraceEnd> {
    let mut fields = ByteCursor::new(event.payload);
    let number = fields.number()?;
    let generation = CollectedGeneration::from_number(fields.number()?).ok_or(TraceEnd::Unreadable("it names a generation that does not exist"))?;
    Ok(StartedCollection { since_start: clock.since_start(event.ticks), number, generation })
}

#[cfg(test)]
#[path = "../tests/unit/trace_reader.rs"]
mod tests;
