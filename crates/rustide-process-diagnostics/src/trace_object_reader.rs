//! The [`TraceObjectReader`] type.

use crate::{byte_cursor::ByteCursor, trace_clock::TraceClock, trace_end::TraceEnd, trace_object::TraceObject};

/// The largest block that is read, in bytes. A runtime makes blocks of about 100 kB.
pub(crate) const MAXIMUM_BLOCK_SIZE: usize = 4 * 1024 * 1024;
/// Why nothing more is read after a block that is larger than that.
pub(crate) const BLOCK_TOO_LARGE: TraceEnd = TraceEnd::Unreadable("a part of it is too large");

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
const PIECE_LENGTH: usize = 64 * 1024;

/// Takes the stream of events that a .NET runtime sends, in the documented format "nettrace", apart into its objects.
///
/// The stream can come from any program, so nothing in it is believed: every length is checked before it is used, no more than one block is held in memory, and
/// more memory is only taken for bytes that have really arrived.
#[derive(Debug)]
pub(crate) struct TraceObjectReader<Source> {
    /// Fills a buffer with the next bytes and returns how many there were, or why there are none.
    source: Source,
    /// The buffer that the source fills. It is kept, so that a program that sends a few bytes at a time does not cost a new one for each.
    piece: Vec<u8>,
    /// What has arrived last.
    arrived: Vec<u8>,
    /// How many bytes at the start of that were read.
    read_length: usize,
    /// How far the place that is read next lies behind a multiple of [`ALIGNMENT`].
    misalignment: usize,
    /// Whether the first object was read.
    has_begun: bool,
}

impl<Source: FnMut(&mut [u8]) -> Result<usize, TraceEnd>> TraceObjectReader<Source> {
    /// Creates a reader of the stream whose bytes come from `source`.
    pub(crate) fn new(source: Source) -> Self {
        Self { source, piece: vec![0; PIECE_LENGTH], arrived: Vec::new(), read_length: 0, misalignment: 0, has_begun: false }
    }

    /// Reads the next object of the stream. The first one is always a [`TraceObject::Beginning`], and no other one is.
    ///
    /// # Errors
    ///
    /// Returns why the stream has ended: [`TraceEnd::Finished`] after the last object, [`BLOCK_TOO_LARGE`] when a block is, [`TraceEnd::Unreadable`] when the
    /// stream is not as the format describes it, and what the source of the bytes returns.
    pub(crate) fn next_object(&mut self) -> Result<TraceObject, TraceEnd> {
        if !self.has_begun {
            let beginning = self.read_beginning()?;
            self.has_begun = true;
            return Ok(beginning);
        }
        match self.read_byte()? {
            NO_OBJECT => return Err(TraceEnd::Finished),
            OBJECT_BEGINS => {}
            _ => return Err(TraceEnd::Unreadable("an object does not begin where it should")),
        }
        let name = self.read_type(BLOCK_VERSION)?;
        let size = self.read_number()?;
        // A negative size is a very large one here.
        let size = usize::try_from(size).ok().filter(|size| *size <= MAXIMUM_BLOCK_SIZE).ok_or(BLOCK_TOO_LARGE)?;
        self.read((ALIGNMENT - self.misalignment) % ALIGNMENT)?;
        let block = self.read(size)?;
        self.read_end()?;
        match name.as_slice() {
            b"EventBlock" => Ok(TraceObject::Events(block)),
            b"MetadataBlock" => Ok(TraceObject::Descriptions(block)),
            b"StackBlock" => Ok(TraceObject::Stacks(block)),
            b"SPBlock" => Ok(TraceObject::SequencePoint(block)),
            _ => Err(TraceEnd::Unreadable("it has an unknown object")),
        }
    }

    /// Reads up to the end of the first object and returns that.
    fn read_beginning(&mut self) -> Result<TraceObject, TraceEnd> {
        if self.read(BEGINNING.len())? != BEGINNING || self.read_byte()? != OBJECT_BEGINS || self.read_type(TRACE_VERSION)? != b"Trace" {
            return Err(TraceEnd::Unreadable("it does not begin as it should"));
        }
        let trace = self.read(TRACE_LENGTH)?;
        self.read_end()?;
        let mut fields = ByteCursor::new(&trace);
        fields.bytes(DATE_LENGTH)?;
        let clock = TraceClock::new(fields.long()?.cast_signed(), fields.long()?.cast_signed())?;
        Ok(TraceObject::Beginning { clock, address_length: fields.number()? })
    }

    /// Reads the type of an object and returns its name.
    fn read_type(&mut self, version: u32) -> Result<Vec<u8>, TraceEnd> {
        if self.read(OBJECT_START.len())? != OBJECT_START {
            return Err(TraceEnd::Unreadable("an object has no type"));
        }
        self.read_number()?;
        if self.read_number()? > version {
            return Err(TraceEnd::Unreadable("its format is newer than Rustide knows"));
        }
        let length = usize::try_from(self.read_number()?).ok().filter(|length| *length <= LONGEST_NAME);
        let name = self.read(length.ok_or(TraceEnd::Unreadable("the name of an object is too long"))?)?;
        self.read_end()?;
        Ok(name)
    }

    /// Reads the byte that ends an object or its type.
    fn read_end(&mut self) -> Result<(), TraceEnd> {
        if self.read_byte()? == OBJECT_ENDS { Ok(()) } else { Err(TraceEnd::Unreadable("an object does not end where it should")) }
    }

    /// Reads a number of four bytes.
    fn read_number(&mut self) -> Result<u32, TraceEnd> {
        let bytes = self.read(4)?;
        ByteCursor::new(&bytes).number()
    }

    /// Reads one byte.
    fn read_byte(&mut self) -> Result<u8, TraceEnd> {
        let bytes = self.read(1)?;
        ByteCursor::new(&bytes).byte()
    }

    /// Reads `count` bytes, and waits for them.
    fn read(&mut self, count: usize) -> Result<Vec<u8>, TraceEnd> {
        while self.arrived.len() - self.read_length < count {
            self.wait_for_more()?;
        }
        let bytes = self.arrived.get(self.read_length..self.read_length + count).unwrap_or_default().to_vec();
        self.read_length += count;
        self.misalignment = (self.misalignment + count) % ALIGNMENT;
        Ok(bytes)
    }

    /// Waits until more bytes arrive.
    fn wait_for_more(&mut self) -> Result<(), TraceEnd> {
        self.arrived.drain(..self.read_length);
        self.read_length = 0;
        let count = (self.source)(&mut self.piece)?;
        self.arrived.extend(self.piece.iter().take(count));
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/trace_object_reader.rs"]
mod tests;
