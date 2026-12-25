//! The [`MemorySnapshotId`] type.

/// Which snapshot of a memory session is meant. No other snapshot of the session ever has the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemorySnapshotId(u64);

impl MemorySnapshotId {
    /// Creates the id with the value `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the value, by which an agent names the snapshot.
    pub const fn get(self) -> u64 {
        self.0
    }
}
