//! The [`HeapEnd`] type.

use crate::{HeapSnapshotError, HeapSnapshotGap, HeapSnapshotLimit, ProcessDiagnosticsError, trace_end::TraceEnd, trace_object_reader::BLOCK_TOO_LARGE};

/// Why a heap snapshot ends without a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeapEnd {
    /// Nothing more is read from the runtime.
    Stream(TraceEnd),
    /// Something else is wrong.
    Failed(HeapSnapshotError),
}

impl HeapEnd {
    /// Returns the end of a snapshot of which this is missing.
    pub(crate) const fn incomplete(gap: HeapSnapshotGap) -> Self {
        Self::Failed(HeapSnapshotError::Incomplete { gap })
    }

    /// Returns what the user is told, or `None` when the snapshot was canceled.
    pub(crate) fn into_error(self) -> Option<HeapSnapshotError> {
        let end = match self {
            Self::Failed(error) => return Some(error),
            Self::Stream(end) => end,
        };
        match end {
            TraceEnd::Unwanted => None,
            TraceEnd::Finished | TraceEnd::Closed | TraceEnd::Late => Some(HeapSnapshotError::Incomplete { gap: HeapSnapshotGap::CollectionEnd }),
            TraceEnd::Unreadable(_) if end == BLOCK_TOO_LARGE => Some(HeapSnapshotError::LimitExceeded { limit: HeapSnapshotLimit::BlockSize }),
            TraceEnd::Unreadable(problem) => Some(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::Unreadable { problem } }),
        }
    }
}

impl From<TraceEnd> for HeapEnd {
    fn from(end: TraceEnd) -> Self {
        Self::Stream(end)
    }
}

impl From<HeapSnapshotError> for HeapEnd {
    fn from(error: HeapSnapshotError) -> Self {
        Self::Failed(error)
    }
}
