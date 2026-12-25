//! The [`CollectedGeneration`] type.

/// The oldest generation of objects that a garbage collection looks through, together with all younger ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CollectedGeneration {
    /// Only the youngest objects.
    Zero,
    /// Also those that have outlived one collection.
    One,
    /// All objects.
    Two,
}

impl CollectedGeneration {
    /// Returns the generation that .NET numbers `number`, or `None` when it has none with this number.
    pub(crate) const fn from_number(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Zero),
            1 => Some(Self::One),
            2 => Some(Self::Two),
            _ => None,
        }
    }

    /// Returns the number that .NET gives this generation.
    pub const fn number(self) -> u32 {
        match self {
            Self::Zero => 0,
            Self::One => 1,
            Self::Two => 2,
        }
    }
}
