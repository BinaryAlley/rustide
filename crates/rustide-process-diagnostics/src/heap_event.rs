//! The [`HeapEvent`] and [`HeapBlockKind`] types.

use crate::described_event::DescribedEvent;

/// The first version of the start of a collection that says which generations it collects.
const FIRST_VERSION_WITH_GENERATION: u32 = 1;

/// An event of the runtime that a heap snapshot needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeapEvent {
    /// The runtime begins to stop the threads of the program.
    Suspending,
    /// The threads of the program go on.
    Resumed,
    /// A garbage collection starts.
    CollectionStarted,
    /// A garbage collection ends.
    CollectionEnded,
    /// Some of what is on the heap.
    Block(HeapBlockKind),
}

/// What an event tells about the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeapBlockKind {
    /// Types.
    Types,
    /// Roots.
    Roots,
    /// Entries of weak tables.
    WeakPairs,
    /// Objects.
    Objects,
    /// References.
    References,
    /// A stretch of the heap.
    Generation,
    /// Static fields.
    StaticFields,
}

impl HeapEvent {
    /// Returns the event that `described` describes, if it is one of these.
    pub(crate) fn from_description(described: &DescribedEvent) -> Option<Self> {
        match described.event? {
            1 if described.version >= FIRST_VERSION_WITH_GENERATION => Some(Self::CollectionStarted),
            1 => None,
            2 => Some(Self::CollectionEnded),
            3 => Some(Self::Resumed),
            9 => Some(Self::Suspending),
            number => HeapBlockKind::from_number(u8::try_from(number).ok()?).map(Self::Block),
        }
    }
}

impl HeapBlockKind {
    /// Returns what the event of the runtime with the number `number` tells about the heap, if anything.
    pub(crate) const fn from_number(number: u8) -> Option<Self> {
        match number {
            15 => Some(Self::Types),
            16 => Some(Self::Roots),
            17 => Some(Self::WeakPairs),
            18 => Some(Self::Objects),
            19 => Some(Self::References),
            23 => Some(Self::Generation),
            38 => Some(Self::StaticFields),
            _ => None,
        }
    }

    /// Returns the number of the event.
    pub(crate) const fn number(self) -> u8 {
        match self {
            Self::Types => 15,
            Self::Roots => 16,
            Self::WeakPairs => 17,
            Self::Objects => 18,
            Self::References => 19,
            Self::Generation => 23,
            Self::StaticFields => 38,
        }
    }
}
