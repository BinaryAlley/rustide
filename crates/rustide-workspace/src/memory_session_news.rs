//! The [`MemorySessionNews`] type.

use std::{sync::Arc, time::Duration};

use crate::{
    KeptHeap, MemorySnapshotError,
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    memory_comparison::ComparedSnapshots,
    snapshot_file::SnapshotFile,
};

/// Something that a background thread has finished for a memory session. Whoever owns the session takes it from [`MemorySession::news`] and gives it to
/// [`MemorySession::take_news`].
///
/// [`MemorySession::news`]: crate::MemorySession::news
/// [`MemorySession::take_news`]: crate::MemorySession::take_news
#[derive(Debug)]
pub struct MemorySessionNews(pub(crate) NewsKind);

/// What is new.
#[derive(Debug)]
pub(crate) enum NewsKind {
    /// Something about the snapshot that the work with this number is for.
    Snapshot(u64, SnapshotNews),
    /// The comparison with this number is finished.
    Compared(u64, Result<ComparedSnapshots, MemorySnapshotError>),
    /// The collection that was asked for is over, or why there was none.
    Collected(Result<(), String>),
    /// The recording of the allocations has begun or ended.
    AllocationsChanged,
    /// The program was asked to end, or why it could not be.
    EndAsked(Result<(), String>),
}

/// What is new about a snapshot.
#[derive(Debug)]
pub(crate) enum SnapshotNews {
    /// The types are counted, so that it can be opened.
    Opened {
        /// How many bytes the process had before, if the operating system tells it.
        process_bytes: Option<u64>,
        /// How long the program stood still, if anybody knows.
        standstill: Option<Duration>,
        /// The objects.
        objects: Arc<KeptObjects>,
    },
    /// The objects are linked by their references.
    Linked(Arc<KeptLinks>),
    /// The work has ended. No thread, file or connection is left of it, and another snapshot can be taken.
    Ended(SnapshotEnd),
}

/// How the work on a snapshot has ended.
#[derive(Debug)]
pub(crate) enum SnapshotEnd {
    /// Everything is known.
    Complete(Arc<KeptTree>),
    /// Everything is known, and the snapshot is kept in a file.
    Stored {
        /// The heap, as the file has it.
        heap: KeptHeap,
        /// The file.
        file: Arc<SnapshotFile>,
    },
    /// Everything is known, but the snapshot could not be kept in a file.
    Unkept {
        /// What holds the objects.
        tree: Arc<KeptTree>,
        /// Why not.
        error: MemorySnapshotError,
    },
    /// The retained sizes were not worked out, because so many bytes of memory are missing or were refused (MEMPROF-125).
    WithoutRetainedSizes(u64),
    /// It has failed or was canceled.
    Failed(MemorySnapshotError),
}
