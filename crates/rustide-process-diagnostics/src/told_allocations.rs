//! The [`ToldAllocations`], [`AllocatedType`] and [`AllocationSample`] types.

use std::time::Duration;

use crate::RuntimeTypeId;

/// Some allocations of a program that its runtime has told together (MEMPROF-097).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToldAllocations {
    /// The types that were not told before. One can be told again.
    pub types: Vec<AllocatedType>,
    /// The calls that led to the samples: for each stack an address in the code of each method, the one that allocated first.
    pub stacks: Vec<Vec<u64>>,
    /// The samples, in no certain order.
    pub samples: Vec<AllocationSample>,
    /// How many events are missing that the runtime could not send.
    pub lost_count: u64,
}

impl ToldAllocations {
    /// Returns whether this says nothing.
    pub const fn is_empty(&self) -> bool {
        self.types.is_empty() && self.samples.is_empty() && self.lost_count == 0
    }
}

/// A type of which something was allocated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocatedType {
    /// The number by which the runtime names it.
    pub id: RuntimeTypeId,
    /// Its name as the runtime writes it, of at most [`ToldType::MAXIMUM_NAME_LENGTH`](crate::ToldType::MAXIMUM_NAME_LENGTH) characters.
    pub name: String,
}

/// One allocation that the runtime has told, which stands for the bytes of many (MEMPROF-091).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationSample {
    /// The session time at which it happened.
    pub time: Duration,
    /// The type of the object.
    pub type_id: RuntimeTypeId,
    /// The number of the thread that allocated it.
    pub thread_id: u64,
    /// The place of its calls in [`ToldAllocations::stacks`], if the runtime told them.
    pub stack: Option<usize>,
    /// How many allocated bytes it stands for.
    pub bytes: u64,
}
