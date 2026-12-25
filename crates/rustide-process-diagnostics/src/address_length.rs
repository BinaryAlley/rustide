//! The [`AddressLength`] type.

use crate::trace_end::TraceEnd;

/// How many bytes an address has in a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddressLength {
    /// In a program of 32 bits.
    Four,
    /// In a program of 64 bits.
    Eight,
}

impl AddressLength {
    /// Returns the length of `count` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when there is no such computer.
    pub(crate) const fn from_bytes(count: u32) -> Result<Self, TraceEnd> {
        match count {
            4 => Ok(Self::Four),
            8 => Ok(Self::Eight),
            _ => Err(TraceEnd::Unreadable("its addresses have an impossible length")),
        }
    }

    /// Returns the count of bytes.
    pub(crate) const fn bytes(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
        }
    }
}
