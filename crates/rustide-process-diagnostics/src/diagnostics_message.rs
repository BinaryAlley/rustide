//! The [`DiagnosticsAnswer`] type and the messages of the diagnostics protocol of the .NET runtime that Rustide uses.

use crate::{byte_cursor::ByteCursor, trace_end::TraceEnd};

/// What every message begins with: the name and version of the protocol.
const MAGIC: &[u8; 14] = b"DOTNET_IPC_V1\0";
/// The length of the header of a message.
const HEADER_LENGTH: usize = 20;

/// The set of commands for streams of events.
const EVENT_PIPE: u8 = 2;
/// The command that stops a stream.
const STOP_TRACING: u8 = 1;
/// The command that starts a stream and says whether the runtime should describe all its code at the end, which Rustide does not need.
const COLLECT_TRACING: u8 = 3;
/// The set of answers.
const SERVER: u8 = 0xFF;
/// The answer that a command was carried out.
const DONE: u8 = 0;
/// The answer that a command was not carried out.
const FAILED: u8 = 0xFF;

/// How much memory the runtime may use for events that were not sent yet, in megabytes. Garbage collections are few.
const BUFFER_MEGABYTES: u32 = 4;
/// The number of the format "nettrace".
const NETTRACE_FORMAT: u32 = 1;
/// The provider of the runtime's own events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";
/// The keyword of the events about garbage collections.
const COLLECTIONS_KEYWORD: u64 = 1;
/// The level that includes the start of each garbage collection.
const INFORMATIONAL_LEVEL: u32 = 4;
/// The keyword of the events about exceptions.
const EXCEPTIONS_KEYWORD: u64 = 0x8000;
/// The level that includes each exception that is thrown, and not the many events about how it is handled.
const ERROR_LEVEL: u32 = 2;

/// The codes of a runtime that has not started far enough to answer.
const NOT_READY_CODES: [u32; 2] = [0x8013_135B, 0x8013_1371];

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

/// Returns the message that asks the runtime to send the events about garbage collections, and nothing else.
pub(crate) fn collect_request() -> Vec<u8> {
    request_for(COLLECTIONS_KEYWORD, INFORMATIONAL_LEVEL)
}

/// Returns the message that asks the runtime to send the events about exceptions that are thrown, and nothing else.
pub(crate) fn exceptions_request() -> Vec<u8> {
    request_for(EXCEPTIONS_KEYWORD, ERROR_LEVEL)
}

/// Returns the message that asks the runtime to send its own events with `keyword` up to `level`.
fn request_for(keyword: u64, level: u32) -> Vec<u8> {
    let name: Vec<u16> = RUNTIME_PROVIDER.encode_utf16().chain([0]).collect();
    let mut payload = Vec::new();
    payload.extend(BUFFER_MEGABYTES.to_le_bytes());
    payload.extend(NETTRACE_FORMAT.to_le_bytes());
    payload.push(0);
    payload.extend(1_u32.to_le_bytes());
    payload.extend(keyword.to_le_bytes());
    payload.extend(level.to_le_bytes());
    payload.extend(u32::try_from(name.len()).unwrap_or(u32::MAX).to_le_bytes());
    payload.extend(name.into_iter().flat_map(u16::to_le_bytes));
    // No arguments for the provider.
    payload.extend(0_u32.to_le_bytes());
    message(COLLECT_TRACING, &payload)
}

/// Returns the message that asks the runtime to stop the stream `session`.
pub(crate) fn stop_request(session: u64) -> Vec<u8> {
    message(STOP_TRACING, &session.to_le_bytes())
}

/// Reads the runtime's answer to the request for events. `read` returns as many bytes as it is asked for, and has read no more than that.
///
/// # Errors
///
/// Returns [`TraceEnd::Unreadable`] when the answer is not as the protocol describes it, and what `read` returns.
pub(crate) fn parse_answer(mut read: impl FnMut(usize) -> Result<Vec<u8>, TraceEnd>) -> Result<DiagnosticsAnswer, TraceEnd> {
    let header = read(HEADER_LENGTH)?;
    let mut fields = ByteCursor::new(&header);
    if fields.bytes(MAGIC.len())? != MAGIC {
        return Err(TraceEnd::Unreadable("its answer has another protocol"));
    }
    let size = usize::from(fields.short()?);
    let command = (fields.byte()?, fields.byte()?);
    let payload = read(size.checked_sub(HEADER_LENGTH).ok_or(TraceEnd::Unreadable("its answer has an impossible size"))?)?;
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

/// Returns the message with the command `command` for streams of events and with `payload`.
fn message(command: u8, payload: &[u8]) -> Vec<u8> {
    let size = u16::try_from(HEADER_LENGTH + payload.len()).unwrap_or(u16::MAX);
    [MAGIC.as_slice(), &size.to_le_bytes(), &[EVENT_PIPE, command, 0, 0], payload].concat()
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_message.rs"]
mod tests;
