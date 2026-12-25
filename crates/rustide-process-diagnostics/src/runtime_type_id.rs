//! The [`RuntimeTypeId`] type.

/// The number by which a .NET runtime names a type in one heap snapshot. Another run of the program gives other numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeTypeId(u64);

impl RuntimeTypeId {
    /// Creates the number that the runtime writes as `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number as the runtime writes it.
    pub const fn get(self) -> u64 {
        self.0
    }
}
