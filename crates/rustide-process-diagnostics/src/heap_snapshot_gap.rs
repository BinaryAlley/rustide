//! The [`HeapSnapshotGap`] type.

use std::fmt;

/// What is missing in what a .NET runtime told of its heap (MEMPROF-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeapSnapshotGap {
    /// A block of objects.
    ObjectBlocks,
    /// A block of references.
    ReferenceBlocks,
    /// A block of roots.
    RootBlocks,
    /// A block of entries of weak tables.
    WeakPairBlocks,
    /// The objects do not have as many references as were told.
    ReferenceCount {
        /// How many the objects say that they have.
        announced: u64,
        /// How many were told.
        told: u64,
    },
    /// An event that a thread of the program has written.
    EventNumbers,
    /// The end of the collection, because the runtime, the connection or the program ended before it.
    CollectionEnd,
}

impl fmt::Display for HeapSnapshotGap {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ObjectBlocks => formatter.write_str("some objects did not arrive"),
            Self::ReferenceBlocks => formatter.write_str("some references did not arrive"),
            Self::RootBlocks => formatter.write_str("some roots did not arrive"),
            Self::WeakPairBlocks => formatter.write_str("some entries of weak tables did not arrive"),
            Self::ReferenceCount { announced, told } => write!(formatter, "the objects have {announced} references and {told} arrived"),
            Self::EventNumbers => formatter.write_str("some events did not arrive"),
            Self::CollectionEnd => formatter.write_str("the program or its runtime ended before everything was told"),
        }
    }
}
