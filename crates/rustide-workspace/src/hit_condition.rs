//! The [`HitCondition`] and [`HitComparison`] types.

use std::num::NonZeroU64;

use crate::BreakpointSettingsError;

/// A condition on how often a breakpoint was hit in the session (BREAKPOINT-081).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitCondition {
    /// How the number of hits compares with the count.
    comparison: HitComparison,
    /// The number that the hits are compared with.
    count: NonZeroU64,
}

/// How the number of hits of a breakpoint compares with the number of its condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitComparison {
    /// It is that number.
    Equal,
    /// It is a multiple of that number.
    MultipleOf,
    /// It is that number or a greater one.
    AtLeast,
}

impl HitComparison {
    /// Every comparison.
    const ALL: [Self; 3] = [Self::Equal, Self::MultipleOf, Self::AtLeast];

    /// Returns the name of the comparison in the file of the breakpoints, in commands and in the state (BREAKPOINT-087).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::MultipleOf => "multiple",
            Self::AtLeast => "atLeast",
        }
    }

    /// Returns the comparison that is called `name`, or `None` when none is.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|comparison| comparison.name() == name)
    }
}

impl HitCondition {
    /// Creates the condition that the number of hits compares with `count` as `comparison` says.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointSettingsError::NoHits`] when `count` is zero.
    pub fn new(comparison: HitComparison, count: u64) -> Result<Self, BreakpointSettingsError> {
        NonZeroU64::new(count).map(|count| Self { comparison, count }).ok_or(BreakpointSettingsError::NoHits)
    }

    /// Returns how the number of hits compares with the count.
    pub const fn comparison(self) -> HitComparison {
        self.comparison
    }

    /// Returns the number that the hits are compared with.
    pub const fn count(self) -> u64 {
        self.count.get()
    }

    /// Returns whether the condition holds at a hit that is the `hits`th.
    pub const fn holds_at(self, hits: u64) -> bool {
        match self.comparison {
            HitComparison::Equal => hits == self.count.get(),
            HitComparison::MultipleOf => hits.is_multiple_of(self.count.get()),
            HitComparison::AtLeast => hits >= self.count.get(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/hit_condition.rs"]
mod tests;
