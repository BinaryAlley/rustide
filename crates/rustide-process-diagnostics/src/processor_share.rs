//! The [`ProcessorShare`] type.

/// How much of all processors of the computer together a program used, from nothing to everything.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct ProcessorShare(f64);

impl ProcessorShare {
    /// Creates a share of `percent`. What lies below 0 or above 100 becomes that limit, and what is no number becomes 0.
    pub const fn new(percent: f64) -> Self {
        if percent.is_nan() { Self(0.0) } else { Self(percent.clamp(0.0, 100.0)) }
    }

    /// Returns the share in percent, from 0 to 100.
    pub const fn percent(self) -> f64 {
        self.0
    }
}
