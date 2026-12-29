//! The [`SurvivedCollection`] type.

use crate::{SurvivedStretch, ToldGeneration};

/// What a garbage collection has left (MEMPROF-044). What was in a collected stretch and in no survivor is dead, and everything else is where it was.
///
/// The runtime has told all of it, but nothing in it was checked against itself: stretches can lie anywhere and reach into each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurvivedCollection {
    /// The number of the collection. The runtime counts them. One in the background can come after others that have a higher number.
    pub number: u32,
    /// The stretches of the heap that it has looked at, as they were before it.
    pub collected: Vec<ToldGeneration>,
    /// What has survived, in the order in which it was told.
    pub survivors: Vec<SurvivedStretch>,
}
