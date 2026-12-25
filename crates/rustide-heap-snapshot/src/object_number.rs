//! The [`ObjectNumber`] type.

/// The number of an object in its snapshot: its place in the order of the addresses, counted from 0 (MEMPROF-120).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectNumber(u32);

impl ObjectNumber {
    /// Creates the number of the object at place `number`.
    pub const fn new(number: u32) -> Self {
        Self(number)
    }

    /// Returns the place in the order of the addresses.
    pub const fn get(self) -> u32 {
        self.0
    }
}
