//! The [`ObjectAddress`] type.

/// Where an object of a running .NET program was in its memory when a heap snapshot was taken. A later collection can move it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectAddress(u64);

impl ObjectAddress {
    /// Creates the address with the value `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the value.
    pub const fn get(self) -> u64 {
        self.0
    }
}
