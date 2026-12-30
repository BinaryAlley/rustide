//! The [`DescribedEvent`] type.

use crate::{byte_cursor::ByteCursor, event_block::TraceEvent, trace_end::TraceEnd};

/// The provider of the runtime's own events.
pub(crate) const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";

/// The provider of the events in which the runtime tells everything that it has when a stream is stopped (MEMPROF-098).
const RUNDOWN_PROVIDER: &str = "Microsoft-Windows-DotNETRuntimeRundown";

/// The provider of the counters that the libraries of .NET keep (MEMPROF-023).
pub(crate) const COUNTER_PROVIDER: &str = "System.Runtime";

/// The name of the events that tell a counter.
const COUNTER_EVENT: &str = "EventCounters";

/// What the description of a kind of event says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DescribedEvent {
    /// The number of the kind, by which the events of the stream name it.
    pub(crate) kind: u32,
    /// The number of the event in the documentation of the runtime, or `None` when it is no event of the runtime itself.
    pub(crate) event: Option<u32>,
    /// The number of the event in the documentation when it tells what the runtime has at the end of a stream, or `None` when it does not.
    pub(crate) rundown_event: Option<u32>,
    /// The version of the event, which has the fields of all earlier ones.
    pub(crate) version: u32,
    /// Whether it tells a counter of the libraries of .NET.
    pub(crate) is_counter: bool,
}

impl DescribedEvent {
    /// Reads `description`, an event of a block of descriptions.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when it is not as the format describes it.
    pub(crate) fn read(description: &TraceEvent<'_>) -> Result<Self, TraceEnd> {
        let mut fields = ByteCursor::new(description.payload);
        let kind = fields.number()?;
        let provider = fields.text()?;
        let event = fields.number()?;
        let name = fields.text()?;
        // The keywords that the event belongs to.
        fields.long()?;
        let version = fields.number()?;
        let is_counter = provider == COUNTER_PROVIDER && name == COUNTER_EVENT;
        let rundown_event = (provider == RUNDOWN_PROVIDER).then_some(event);
        Ok(Self { kind, event: (provider == RUNTIME_PROVIDER).then_some(event), rundown_event, version, is_counter })
    }
}
