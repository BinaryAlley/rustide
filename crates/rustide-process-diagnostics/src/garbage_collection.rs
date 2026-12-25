//! The [`GarbageCollection`] type.

use std::time::Duration;

use crate::CollectedGeneration;

/// The start of a garbage collection of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GarbageCollection {
    /// The session time at which it started.
    pub time: Duration,
    /// Which collection of the program this is, counted from 1 by the runtime. A gap says that others were not told of, such as those before the runtime was
    /// asked.
    pub number: u32,
    /// The generation that it collects.
    pub generation: CollectedGeneration,
}
