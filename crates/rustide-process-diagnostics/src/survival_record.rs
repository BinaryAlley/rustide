//! The [`SurvivalRecord`] and [`SurvivalRecordKind`] types.

use crate::{
    SurvivedStretch, ToldGeneration, address_length::AddressLength, byte_cursor::ByteCursor, described_event::DescribedEvent, heap_fields::HeapFields,
    trace_end::TraceEnd,
};

/// The first version of the start of a collection that says which generations it collects.
const FIRST_VERSION_WITH_GENERATION: u32 = 1;

/// How many bytes stand before the mechanisms in the summary of a collection: the wanted size, and four numbers.
const BYTES_BEFORE_MECHANISMS: usize = 24;
/// Set in the mechanisms of a collection that has moved objects.
const HAS_MOVED: u32 = 1 << 1;
/// The manner of a collection that runs in the background.
const IN_BACKGROUND: u32 = 1;

/// A kind of event that tells which objects survive a collection (MEMPROF-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurvivalRecordKind {
    /// A collection starts.
    Started,
    /// A collection ends.
    Ended,
    /// Stretches that stayed where they were.
    Staying,
    /// Stretches that were moved.
    Moved,
    /// A stretch of a generation.
    Generation,
    /// The summary of a collection.
    Summary,
}

/// What such an event says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SurvivalRecord {
    /// A collection starts.
    Started {
        /// Its number.
        number: u32,
        /// The oldest generation that it looks at.
        generation: u32,
        /// Whether the program goes on while it runs.
        is_in_background: bool,
    },
    /// A collection ends.
    Ended {
        /// Its number.
        number: u32,
        /// The oldest generation that it has looked at.
        generation: u32,
    },
    /// Stretches that have survived.
    Survivors {
        /// Which block of its kind it is, counted from 0 each time that a thread goes through a part of the heap.
        index: u32,
        /// Whether they were moved.
        is_moved: bool,
        /// Whether the runtime had to send it because it had no room for more.
        is_full: bool,
        /// The stretches.
        stretches: Vec<SurvivedStretch>,
    },
    /// A stretch of a generation.
    Generation(ToldGeneration),
    /// The summary of a collection.
    Summary {
        /// Whether it has moved objects.
        has_moved: bool,
    },
}

impl SurvivalRecordKind {
    /// Returns the kind that `described` describes, if it is one of these.
    pub(crate) fn from_description(described: &DescribedEvent) -> Option<Self> {
        match described.event? {
            1 if described.version >= FIRST_VERSION_WITH_GENERATION => Some(Self::Started),
            2 => Some(Self::Ended),
            21 => Some(Self::Staying),
            22 => Some(Self::Moved),
            23 => Some(Self::Generation),
            205 => Some(Self::Summary),
            _ => None,
        }
    }
}

impl SurvivalRecord {
    /// Reads `payload` as an event of the kind `kind` in a program whose addresses are as long as `address_length` says.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when there is less than the event itself says.
    pub(crate) fn read(kind: SurvivalRecordKind, payload: &[u8], address_length: AddressLength) -> Result<Self, TraceEnd> {
        let mut fields = ByteCursor::new(payload);
        Ok(match kind {
            SurvivalRecordKind::Started => {
                let (number, generation, _reason, manner) = (fields.number()?, fields.number()?, fields.number()?, fields.number()?);
                Self::Started { number, generation, is_in_background: manner == IN_BACKGROUND }
            }
            SurvivalRecordKind::Ended => Self::Ended { number: fields.number()?, generation: fields.number()? },
            SurvivalRecordKind::Staying | SurvivalRecordKind::Moved => {
                let is_moved = kind == SurvivalRecordKind::Moved;
                let (index, is_full, stretches) = HeapFields::new(payload, address_length).survivors(is_moved)?;
                Self::Survivors { index, is_moved, is_full, stretches }
            }
            SurvivalRecordKind::Generation => Self::Generation(HeapFields::new(payload, address_length).generation()?),
            SurvivalRecordKind::Summary => {
                fields.bytes(BYTES_BEFORE_MECHANISMS)?;
                Self::Summary { has_moved: fields.number()? & HAS_MOVED != 0 }
            }
        })
    }

    /// Returns how many stretches it has.
    pub(crate) const fn stretch_count(&self) -> usize {
        match self {
            Self::Survivors { stretches, .. } => stretches.len(),
            Self::Started { .. } | Self::Ended { .. } | Self::Generation(_) | Self::Summary { .. } => 1,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/survival_record.rs"]
mod tests;
