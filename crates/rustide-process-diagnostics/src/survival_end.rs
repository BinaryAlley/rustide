//! The [`SurvivalEnd`] type.

use crate::{HeapSnapshotError, HeapSnapshotGap, ProcessDiagnosticsError, SurvivalError, heap_end::HeapEnd, trace_end::TraceEnd};

/// Why the survivors of collections are not read any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SurvivalEnd {
    /// Nothing more is read from the runtime.
    Stream(TraceEnd),
    /// Something else is wrong.
    Failed(SurvivalError),
}

impl SurvivalEnd {
    /// Returns what is told about it, or `None` when nobody wants to know any more.
    pub(crate) fn into_error(self) -> Option<SurvivalError> {
        match self {
            Self::Failed(error) => Some(error),
            Self::Stream(TraceEnd::Unwanted) => None,
            Self::Stream(TraceEnd::Finished | TraceEnd::Closed | TraceEnd::Late) => Some(SurvivalError::Stopped),
            Self::Stream(TraceEnd::Unreadable(problem)) => Some(SurvivalError::Runtime { error: ProcessDiagnosticsError::Unreadable { problem } }),
        }
    }
}

impl From<TraceEnd> for SurvivalEnd {
    fn from(end: TraceEnd) -> Self {
        Self::Stream(end)
    }
}

impl From<SurvivalError> for SurvivalEnd {
    fn from(error: SurvivalError) -> Self {
        Self::Failed(error)
    }
}

impl From<HeapEnd> for SurvivalEnd {
    /// The numbers of the events are watched in the same way as for a snapshot.
    fn from(end: HeapEnd) -> Self {
        match end {
            HeapEnd::Stream(end) => Self::Stream(end),
            HeapEnd::Failed(HeapSnapshotError::Incomplete { gap: HeapSnapshotGap::EventNumbers }) => Self::Failed(SurvivalError::EventsLost),
            HeapEnd::Failed(_) => Self::Failed(SurvivalError::Contradiction { problem: "the numbers of its events are wrong" }),
        }
    }
}
