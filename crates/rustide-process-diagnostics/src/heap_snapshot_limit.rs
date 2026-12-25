//! The [`HeapSnapshotLimit`] type.

use std::fmt;

/// Something of which a heap snapshot can only have so much (MEMPROF-124).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeapSnapshotLimit {
    /// The objects.
    Objects,
    /// The references between them.
    References,
    /// The types. One that is told twice counts twice.
    Types,
    /// The bytes that the runtime sends as one block.
    BlockSize,
}

impl HeapSnapshotLimit {
    /// Returns how much of it there can be.
    pub const fn maximum(self) -> u64 {
        match self {
            Self::Objects => 1_000_000_000,
            Self::References => 4_000_000_000,
            Self::Types => 1_000_000,
            Self::BlockSize => 4 * 1024 * 1024,
        }
    }
}

impl fmt::Display for HeapSnapshotLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let maximum = self.maximum();
        match self {
            Self::Objects => write!(formatter, "{maximum} objects"),
            Self::References => write!(formatter, "{maximum} references"),
            Self::Types => write!(formatter, "{maximum} types"),
            Self::BlockSize => write!(formatter, "{maximum} bytes in one block"),
        }
    }
}
