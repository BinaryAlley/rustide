//! The [`SurvivedStretch`] type.

use crate::ObjectAddress;

/// A stretch of memory whose objects have survived a garbage collection (MEMPROF-044), as the runtime tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivedStretch {
    /// Where it began before the collection.
    pub from: ObjectAddress,
    /// Where it begins after it, which is the same when it was not moved.
    pub to: ObjectAddress,
    /// How many bytes it has.
    pub length: u64,
}
