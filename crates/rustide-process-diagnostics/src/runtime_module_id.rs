//! The [`RuntimeModuleId`] type.

/// The number by which a .NET runtime names a module, which is a file with code. It tells no name for it (MEMPROF-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeModuleId(u64);

impl RuntimeModuleId {
    /// Creates the number that the runtime writes as `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number as the runtime writes it.
    pub const fn get(self) -> u64 {
        self.0
    }
}
