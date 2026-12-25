//! The [`DescribedEvent`] type.

use crate::{byte_cursor::ByteCursor, event_block::TraceEvent, trace_end::TraceEnd};

/// The provider of the runtime's own events.
pub(crate) const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";

/// What the description of a kind of event says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DescribedEvent {
    /// The number of the kind, by which the events of the stream name it.
    pub(crate) kind: u32,
    /// The number of the event in the documentation of the runtime, or `None` when it is no event of the runtime itself.
    pub(crate) event: Option<u32>,
    /// The version of the event, which has the fields of all earlier ones.
    pub(crate) version: u32,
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
        fields.text()?;
        // The keywords that the event belongs to.
        fields.long()?;
        let version = fields.number()?;
        Ok(Self { kind, event: (provider == RUNTIME_PROVIDER).then_some(event), version })
    }
}
