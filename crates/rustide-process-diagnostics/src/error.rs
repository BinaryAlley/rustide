//! The [`ProcessDiagnosticsError`], [`HeapSnapshotError`] and [`SurvivalError`] types.

use std::{io, time::Duration};

use crate::{HeapSnapshotGap, HeapSnapshotLimit};

/// Why some numbers of a process are not collected. The messages can be shown to the user (DIAGTOOLS-008).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessDiagnosticsError {
    /// The operating system does not tell how much the process uses.
    #[error("the operating system does not tell how much memory and processor time the program uses: {reason}")]
    UsageRefused {
        /// What the operating system reported.
        reason: String,
    },
    /// No runtime listened for diagnostics.
    #[error("no .NET runtime that tells what it does was found in the program within {} seconds", limit.as_secs())]
    NoRuntime {
        /// How much session time it had.
        limit: Duration,
    },
    /// A runtime listened and did not answer.
    #[error("the .NET runtime of the program did not answer within {} seconds", limit.as_secs())]
    NoAnswer {
        /// How much session time it had.
        limit: Duration,
    },
    /// The runtime does not want to tell what it does.
    #[error("the .NET runtime of the program refused to tell what it does (error {code:#010X})")]
    RuntimeRefused {
        /// The code that the runtime gave as the reason.
        code: u32,
    },
    /// What the runtime sent is not what its protocol describes.
    #[error("what the .NET runtime of the program sent makes no sense: {problem}")]
    Unreadable {
        /// What is wrong with it.
        problem: &'static str,
    },
    /// The runtime stopped telling while the program went on.
    #[error("the .NET runtime of the program stopped telling what it does")]
    RuntimeStopped,
    /// The operating system gave no thread to collect on.
    #[error("the numbers cannot be collected because no thread could be started: {reason}")]
    NoThread {
        /// What the operating system reported.
        reason: String,
    },
}

/// Why there is no heap snapshot. The messages can be shown to the user (MEMPROF-039).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeapSnapshotError {
    /// The runtime cannot be asked, or what it sent makes no sense.
    #[error("{error}")]
    Runtime {
        /// What is wrong with it.
        error: ProcessDiagnosticsError,
    },
    /// The runtime answered and began no collection.
    #[error("the .NET runtime of the program did not begin with the snapshot within {} seconds", limit.as_secs())]
    NotBegun {
        /// How much session time it had.
        limit: Duration,
    },
    /// The collection began and nothing more came.
    #[error("the .NET runtime of the program sent nothing for {} seconds in the middle of the snapshot", limit.as_secs())]
    Silent {
        /// How much session time it had.
        limit: Duration,
    },
    /// Something is missing, so the snapshot would show wrong numbers.
    #[error("the snapshot is incomplete: {gap}")]
    Incomplete {
        /// What is missing.
        gap: HeapSnapshotGap,
    },
    /// There is more on the heap than a snapshot can have.
    #[error("the heap is too large for a snapshot, which can have {limit}")]
    LimitExceeded {
        /// The limit that was passed.
        limit: HeapSnapshotLimit,
    },
    /// The file of the snapshot could not be made, written or read.
    #[error("the file of the snapshot cannot be used: {reason}")]
    FileFailed {
        /// What is wrong with it.
        reason: String,
    },
}

/// Why it is not known any more which objects survive the collections of a program. The messages can be shown to the user (MEMPROF-044).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SurvivalError {
    /// The runtime cannot be asked, or what it sent makes no sense.
    #[error("{error}")]
    Runtime {
        /// What is wrong with it.
        error: ProcessDiagnosticsError,
    },
    /// Events are missing.
    #[error("some of what the .NET runtime of the program told about its garbage collections was lost")]
    EventsLost,
    /// The runtime has left out survivors without saying so.
    #[error("a garbage collection had more survivors than the .NET runtime of the program can tell reliably")]
    SurvivorsLeftOut,
    /// What the runtime told contradicts itself.
    #[error("what the .NET runtime of the program told about its garbage collections contradicts itself: {problem}")]
    Contradiction {
        /// What does not fit.
        problem: &'static str,
    },
    /// There are more stretches than may be kept.
    #[error("the garbage collections of the program have more than {limit} pieces of memory to follow")]
    TooMany {
        /// How many there may be.
        limit: usize,
    },
    /// The program has ended or its runtime tells nothing more.
    #[error("the .NET runtime of the program tells nothing more about its garbage collections")]
    Stopped,
}

impl From<io::Error> for HeapSnapshotError {
    fn from(error: io::Error) -> Self {
        Self::FileFailed { reason: error.to_string() }
    }
}
