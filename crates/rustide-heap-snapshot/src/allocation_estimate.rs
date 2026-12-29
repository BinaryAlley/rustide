//! The [`AllocationEstimate`] type.

use std::ops::AddAssign;

/// How many bytes were allocated, worked out from samples (MEMPROF-091).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AllocationEstimate {
    /// The bytes that the samples stand for together.
    pub bytes: u64,
    /// How many samples these are. It is not the number of objects, which nobody knows.
    pub sample_count: u64,
}

impl AllocationEstimate {
    /// From how many samples on an estimate is not rough any more. With 10 of them the error is about half of the number.
    pub const RELIABLE_SAMPLE_COUNT: u64 = 10;

    /// Returns whether there are so few samples that the number is only a rough one.
    pub const fn is_rough(self) -> bool {
        self.sample_count < Self::RELIABLE_SAMPLE_COUNT
    }
}

impl AddAssign for AllocationEstimate {
    fn add_assign(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.sample_count = self.sample_count.saturating_add(other.sample_count);
    }
}
