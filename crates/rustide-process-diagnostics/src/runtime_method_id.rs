//! The [`RuntimeMethodId`] type.

/// The number by which a .NET runtime names a method. It tells no name for it (MEMPROF-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeMethodId(u64);

impl RuntimeMethodId {
    /// Creates the number that the runtime writes as `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number as the runtime writes it.
    pub const fn get(self) -> u64 {
        self.0
    }
}
