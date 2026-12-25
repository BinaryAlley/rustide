//! The [`TypeNumber`] type.

/// The number of a type in its snapshot, counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeNumber(u32);

impl TypeNumber {
    /// Creates the number of the type at place `number`.
    pub const fn new(number: u32) -> Self {
        Self(number)
    }

    /// Returns the place in the list of types.
    pub const fn get(self) -> u32 {
        self.0
    }
}
