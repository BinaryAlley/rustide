//! The [`TraceObject`] type.

use crate::trace_clock::TraceClock;

/// An object in the stream of events of a .NET runtime. Those with bytes have the content of a block, which nobody has looked at yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TraceObject {
    /// The first object, which tells about the whole stream.
    Beginning {
        /// The clock of the events.
        clock: TraceClock,
        /// How many bytes an address has in the program, as the runtime says.
        address_length: u32,
    },
    /// Some events.
    Events(Vec<u8>),
    /// Descriptions of kinds of event.
    Descriptions(Vec<u8>),
    /// The stacks of calls of some events, which nobody here needs.
    Stacks,
    /// A place at which the runtime has written everything up to a time, with the number of the last event of each thread.
    SequencePoint(Vec<u8>),
}
