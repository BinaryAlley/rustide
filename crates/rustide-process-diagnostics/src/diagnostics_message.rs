//! The [`DiagnosticsAnswer`] type and the messages of the diagnostics protocol of the .NET runtime that Rustide uses.

use std::{
    char::{REPLACEMENT_CHARACTER, decode_utf16},
    slice::ChunksExact,
};

use crate::{
    byte_cursor::ByteCursor,
    described_event::{COUNTER_PROVIDER, RUNTIME_PROVIDER},
    trace_end::TraceEnd,
};

/// What every message begins with: the name and version of the protocol.
const MAGIC: &[u8; 14] = b"DOTNET_IPC_V1\0";
/// The length of the header of a message.
const HEADER_LENGTH: usize = 20;
/// The length of what the answer about a process begins with: its number, and a number of 16 bytes that no other process has.
const PROCESS_IDENTITY_LENGTH: usize = 24;

/// The set of commands for dumps.
const DUMPS: u8 = 1;
/// The command that writes a dump.
const WRITE_DUMP: u8 = 1;
/// The kind of dump that has the heap, and not the code and the data of the loaded files.
const DUMP_WITH_HEAP: u32 = 2;
/// The set of commands for streams of events.
const EVENT_PIPE: u8 = 2;
/// The set of commands for the process.
const PROCESS: u8 = 4;
/// The command that asks about the process, in the form that also tells the name of its entry assembly. A runtime knows it since .NET 6.
const PROCESS_DETAILS: u8 = 4;
/// The command that stops a stream.
const STOP_TRACING: u8 = 1;
/// The command that starts a stream and says whether the runtime should describe all its code at the end.
const COLLECT_TRACING: u8 = 3;
/// The command that starts a stream and says also what happens when the program is faster than the stream. A runtime knows it since .NET 11.
const COLLECT_TRACING_WITH_WAITING: u8 = 7;
/// The set of answers.
const SERVER: u8 = 0xFF;
/// The answer that a command was carried out.
const DONE: u8 = 0;
/// The answer that a command was not carried out.
const FAILED: u8 = 0xFF;

/// How much memory the runtime may use for events that were not sent yet, in megabytes. Garbage collections are few.
const BUFFER_MEGABYTES: u32 = 4;
/// How much it may use for the events of a heap snapshot (MEMPROF-111).
const SNAPSHOT_BUFFER_MEGABYTES: u32 = 1_024;
/// The number of the format "nettrace".
const NETTRACE_FORMAT: u32 = 1;
/// The keyword of the events about garbage collections.
const COLLECTIONS_KEYWORD: u64 = 1;
/// The level that includes the start of each garbage collection.
const INFORMATIONAL_LEVEL: u32 = 4;
/// The keyword of the events about exceptions.
const EXCEPTIONS_KEYWORD: u64 = 0x8000;
/// The level that includes each exception that is thrown, and not the many events about how it is handled.
const ERROR_LEVEL: u32 = 2;

/// The keywords of the events of a heap snapshot (MEMPROF-110): garbage collections, types with their names, everything on the heap, a collection at once, and
/// the stretches of the generations.
const SNAPSHOT_KEYWORDS: u64 = 0x1D8_0001;

/// The keywords that let the runtime run a full collection at once and tell of it (MEMPROF-024).
const FULL_COLLECTION_KEYWORDS: u64 = 0x80_0001;

/// What lets the libraries of .NET tell their counters once a second.
const COUNTER_ARGUMENTS: &str = "EventCounterIntervalSec=1";

/// The keywords of the events that tell which objects survive a collection (MEMPROF-044): garbage collections, and what survives and moves.
const SURVIVAL_KEYWORDS: u64 = 0x40_0001;
/// How much memory the runtime may use for these, in megabytes. More than that are lost, and the program does not wait.
const SURVIVAL_BUFFER_MEGABYTES: u32 = 64;

/// The keywords of the events that tell of allocations (MEMPROF-097): those of the garbage collector, and samples that are chosen at random.
const ALLOCATION_KEYWORDS: u64 = 0x800_0000_0001;
/// How much memory the runtime may use for these, in megabytes. More than that are lost, and the program does not wait.
const ALLOCATION_BUFFER_MEGABYTES: u32 = 64;
/// The keywords of the events that name modules and compiled methods (MEMPROF-098): what is loaded, and what is compiled now or was before.
const METHOD_KEYWORDS: u64 = 0x38;
/// How much memory the runtime may use for these, in megabytes. It tells all methods at once, and does not wait until there is room.
const METHOD_BUFFER_MEGABYTES: u32 = 256;
/// The level that includes each allocation of which the runtime tells, and the names of methods.
const VERBOSE_LEVEL: u32 = 5;

/// The code of a runtime that does not know a command.
pub(crate) const UNKNOWN_COMMAND: u32 = 0x8013_1385;
/// The codes of a runtime that has not started far enough to answer.
const NOT_READY_CODES: [u32; 2] = [0x8013_135B, 0x8013_1371];

/// Whether the runtime describes all code that it has when a stream is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodeAtEnd {
    /// It does not.
    LeftOut,
    /// It does, which takes a while.
    Described,
}

/// What the runtime answers to the request for events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiagnosticsAnswer {
    /// The events follow on the same connection.
    Collecting {
        /// The number by which the stream is stopped.
        session: u64,
    },
    /// The runtime has not started far enough, so it can be asked again.
    NotReady,
    /// The runtime does not send events.
    Refused {
        /// The runtime's code for the reason.
        code: u32,
    },
}

/// What the runtime answers to the request for a dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DumpAnswer {
    /// The dump is written.
    Written,
    /// The runtime has not started far enough, so it can be asked again.
    NotReady,
    /// The runtime writes no dump, or could not.
    Refused {
        /// The runtime's code for the reason.
        code: u32,
    },
}

/// Returns the message that asks the runtime to write a dump with its heap to a file at `path`, or `None` when the path is too long for a message.
pub(crate) fn dump_request(path: &str) -> Option<Vec<u8>> {
    let units: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut payload = Vec::new();
    payload.extend(u32::try_from(units.len()).ok()?.to_le_bytes());
    payload.extend(units.into_iter().flat_map(u16::to_le_bytes));
    payload.extend(DUMP_WITH_HEAP.to_le_bytes());
    // Nothing is written about the work on it, which would go to the output of the program.
    payload.extend(0_u32.to_le_bytes());
    let is_short_enough = u16::try_from(HEADER_LENGTH + payload.len()).is_ok();
    is_short_enough.then(|| message((DUMPS, WRITE_DUMP), &payload))
}

/// Returns the message that asks the runtime to send the events about garbage collections, and nothing else.
pub(crate) fn collect_request() -> Vec<u8> {
    request_for(COLLECTIONS_KEYWORD, INFORMATIONAL_LEVEL)
}

/// Returns the message that asks the runtime to send the events about exceptions that are thrown, and nothing else.
pub(crate) fn exceptions_request() -> Vec<u8> {
    request_for(EXCEPTIONS_KEYWORD, ERROR_LEVEL)
}

/// Returns the message that asks for the garbage collections with the sizes of the heap after each, and for the counters of the runtime once a second
/// (MEMPROF-023).
pub(crate) fn memory_request() -> Vec<u8> {
    let sources = [event_source(RUNTIME_PROVIDER, COLLECTIONS_KEYWORD, ""), event_source(COUNTER_PROVIDER, 0, COUNTER_ARGUMENTS)];
    let mut payload = Vec::new();
    payload.extend(BUFFER_MEGABYTES.to_le_bytes());
    payload.extend(NETTRACE_FORMAT.to_le_bytes());
    payload.push(0);
    payload.extend(2_u32.to_le_bytes());
    payload.extend(sources.concat());
    message((EVENT_PIPE, COLLECT_TRACING), &payload)
}

/// Returns the message that lets the runtime run a full garbage collection and tell of it (MEMPROF-024).
pub(crate) fn full_collection_request() -> Vec<u8> {
    request_for(FULL_COLLECTION_KEYWORDS, INFORMATIONAL_LEVEL)
}

/// Returns the message that asks the runtime to collect and to tell everything that is on the heap then, and lets the program wait when that does not fit.
pub(crate) fn snapshot_request() -> Vec<u8> {
    let mut payload = Vec::new();
    // The events are sent over the connection.
    payload.extend(0_u32.to_le_bytes());
    payload.extend(SNAPSHOT_BUFFER_MEGABYTES.to_le_bytes());
    payload.extend(NETTRACE_FORMAT.to_le_bytes());
    // Nothing is described at the end, and no event has the calls that led to it.
    payload.extend(0_u64.to_le_bytes());
    payload.push(0);
    payload.extend(provider(SNAPSHOT_KEYWORDS, INFORMATIONAL_LEVEL));
    // None of the events is left out.
    payload.push(0);
    payload.extend(0_u32.to_le_bytes());
    // The program waits as long as there is no room.
    payload.extend(1_u32.to_le_bytes());
    message((EVENT_PIPE, COLLECT_TRACING_WITH_WAITING), &payload)
}

/// Returns the message that asks for the same as [`snapshot_request`] in the form that every runtime knows. Events that do not fit are lost.
pub(crate) fn older_snapshot_request() -> Vec<u8> {
    collect_message(SNAPSHOT_BUFFER_MEGABYTES, SNAPSHOT_KEYWORDS, INFORMATIONAL_LEVEL)
}

/// Returns the message that asks the runtime to tell of each collection what survives it and where that goes (MEMPROF-044).
pub(crate) fn survival_request() -> Vec<u8> {
    collect_message(SURVIVAL_BUFFER_MEGABYTES, SURVIVAL_KEYWORDS, INFORMATIONAL_LEVEL)
}

/// Returns the message that asks the runtime to tell of some of its allocations (MEMPROF-097).
pub(crate) fn allocations_request() -> Vec<u8> {
    collect_message(ALLOCATION_BUFFER_MEGABYTES, ALLOCATION_KEYWORDS, VERBOSE_LEVEL)
}

/// Returns the message that asks the runtime to name each method that it compiles, and all that it has when it is stopped (MEMPROF-098).
pub(crate) fn methods_request() -> Vec<u8> {
    collect_message_with_end(METHOD_BUFFER_MEGABYTES, METHOD_KEYWORDS, VERBOSE_LEVEL, CodeAtEnd::Described)
}

/// Returns the message that asks the runtime to send its own events with `keyword` up to `level`.
fn request_for(keyword: u64, level: u32) -> Vec<u8> {
    collect_message(BUFFER_MEGABYTES, keyword, level)
}

/// Returns the message that asks the runtime to send its own events with `keywords` up to `level`, of which `megabytes` can wait.
fn collect_message(megabytes: u32, keywords: u64, level: u32) -> Vec<u8> {
    collect_message_with_end(megabytes, keywords, level, CodeAtEnd::LeftOut)
}

/// Returns the message of [`collect_message`], which also says whether the runtime describes its code when the stream is stopped.
fn collect_message_with_end(megabytes: u32, keywords: u64, level: u32, code: CodeAtEnd) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend(megabytes.to_le_bytes());
    payload.extend(NETTRACE_FORMAT.to_le_bytes());
    payload.push(match code {
        CodeAtEnd::LeftOut => 0,
        CodeAtEnd::Described => 1,
    });
    payload.extend(provider(keywords, level));
    message((EVENT_PIPE, COLLECT_TRACING), &payload)
}

/// Returns the part of a request that names the runtime's own events with `keywords` up to `level`, and no others.
fn provider(keywords: u64, level: u32) -> Vec<u8> {
    let name: Vec<u16> = RUNTIME_PROVIDER.encode_utf16().chain([0]).collect();
    let mut fields = Vec::new();
    fields.extend(1_u32.to_le_bytes());
    fields.extend(keywords.to_le_bytes());
    fields.extend(level.to_le_bytes());
    fields.extend(u32::try_from(name.len()).unwrap_or(u32::MAX).to_le_bytes());
    fields.extend(name.into_iter().flat_map(u16::to_le_bytes));
    // No arguments for the provider.
    fields.extend(0_u32.to_le_bytes());
    fields
}

/// Returns the part of a request that names the events of the provider `name` with `keywords` up to the informational ones, and passes `arguments` to it.
fn event_source(name: &str, keywords: u64, arguments: &str) -> Vec<u8> {
    let mut fields = Vec::new();
    fields.extend(keywords.to_le_bytes());
    fields.extend(INFORMATIONAL_LEVEL.to_le_bytes());
    for text in [name, arguments] {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        fields.extend(u32::try_from(units.len()).unwrap_or(u32::MAX).to_le_bytes());
        fields.extend(units.into_iter().flat_map(u16::to_le_bytes));
    }
    fields
}

/// Returns the message that asks the runtime to stop the stream `session`.
pub(crate) fn stop_request(session: u64) -> Vec<u8> {
    message((EVENT_PIPE, STOP_TRACING), &session.to_le_bytes())
}

/// Returns the message that asks the runtime about its process.
pub(crate) fn process_request() -> Vec<u8> {
    message((PROCESS, PROCESS_DETAILS), &[])
}

/// Reads the runtime's answer to [`process_request`] and returns the name of the entry assembly, which is empty when there is none. `read` is as for
/// [`parse_answer`]. The answer also has the command line of the program, which can hold secrets and is not kept (MEMPROF-145).
///
/// # Errors
///
/// Returns [`TraceEnd::Unreadable`] when the runtime does not know the command or its answer is not as the protocol describes it, and what `read` returns.
pub(crate) fn parse_entry_assembly(read: impl FnMut(usize) -> Result<Vec<u8>, TraceEnd>) -> Result<String, TraceEnd> {
    let (command, payload) = read_message(read)?;
    if command != (SERVER, DONE) {
        return Err(TraceEnd::Unreadable("its answer is none"));
    }
    let mut details = ByteCursor::new(&payload);
    details.bytes(PROCESS_IDENTITY_LENGTH)?;
    // The command line, the operating system and the kind of processor.
    for _ in 0..3 {
        let _skipped: ChunksExact<'_, u8> = counted_units(&mut details)?;
    }
    let units = counted_units(&mut details)?.map(|unit| u16::from_le_bytes(unit.try_into().unwrap_or_default()));
    Ok(decode_utf16(units.take_while(|unit| *unit != 0)).map(|character| character.unwrap_or(REPLACEMENT_CHARACTER)).collect())
}

/// Reads the runtime's answer to the request for events. `read` returns as many bytes as it is asked for, and has read no more than that.
///
/// # Errors
///
/// Returns [`TraceEnd::Unreadable`] when the answer is not as the protocol describes it, and what `read` returns.
pub(crate) fn parse_answer(read: impl FnMut(usize) -> Result<Vec<u8>, TraceEnd>) -> Result<DiagnosticsAnswer, TraceEnd> {
    let (command, payload) = read_message(read)?;
    let mut details = ByteCursor::new(&payload);
    match command {
        (SERVER, DONE) => Ok(DiagnosticsAnswer::Collecting { session: details.long()? }),
        (SERVER, FAILED) => {
            let code = details.number()?;
            Ok(if NOT_READY_CODES.contains(&code) { DiagnosticsAnswer::NotReady } else { DiagnosticsAnswer::Refused { code } })
        }
        _ => Err(TraceEnd::Unreadable("its answer is none")),
    }
}

/// Reads the runtime's answer to [`dump_request`]. `read` is as for [`parse_answer`].
///
/// # Errors
///
/// Returns [`TraceEnd::Unreadable`] when the answer is not as the protocol describes it, and what `read` returns.
pub(crate) fn parse_dump_answer(read: impl FnMut(usize) -> Result<Vec<u8>, TraceEnd>) -> Result<DumpAnswer, TraceEnd> {
    let (command, payload) = read_message(read)?;
    if command != (SERVER, DONE) && command != (SERVER, FAILED) {
        return Err(TraceEnd::Unreadable("its answer is none"));
    }
    // Both kinds of answers have a code, and a command that was carried out can have failed to write the dump all the same.
    match ByteCursor::new(&payload).number()? {
        0 if command == (SERVER, DONE) => Ok(DumpAnswer::Written),
        code if NOT_READY_CODES.contains(&code) => Ok(DumpAnswer::NotReady),
        code => Ok(DumpAnswer::Refused { code }),
    }
}

/// Returns the message with `command`, which is a set of commands and the number in it, and with `payload`.
fn message((set, number): (u8, u8), payload: &[u8]) -> Vec<u8> {
    let size = u16::try_from(HEADER_LENGTH + payload.len()).unwrap_or(u16::MAX);
    [MAGIC.as_slice(), &size.to_le_bytes(), &[set, number, 0, 0], payload].concat()
}

/// Reads a message and returns its command and its payload.
fn read_message(mut read: impl FnMut(usize) -> Result<Vec<u8>, TraceEnd>) -> Result<((u8, u8), Vec<u8>), TraceEnd> {
    let header = read(HEADER_LENGTH)?;
    let mut fields = ByteCursor::new(&header);
    if fields.bytes(MAGIC.len())? != MAGIC {
        return Err(TraceEnd::Unreadable("its answer has another protocol"));
    }
    let size = usize::from(fields.short()?);
    let command = (fields.byte()?, fields.byte()?);
    let payload = read(size.checked_sub(HEADER_LENGTH).ok_or(TraceEnd::Unreadable("its answer has an impossible size"))?)?;
    Ok((command, payload))
}

/// Reads a text that begins with its length, and returns its units of UTF-16, of two bytes each.
fn counted_units<'message>(fields: &mut ByteCursor<'message>) -> Result<ChunksExact<'message, u8>, TraceEnd> {
    let count = fields.number()?;
    fields.entries(count, 2)
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_message.rs"]
mod tests;
