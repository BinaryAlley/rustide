//! The [`ToldObject`] type.

use crate::{ObjectAddress, RuntimeTypeId};

/// An object on the heap, as a .NET runtime tells of it. What is in it is not told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToldObject {
    /// Where it is.
    pub address: ObjectAddress,
    /// How many bytes it takes.
    pub size: u64,
    /// Its type. The runtime does not name every type (MEMPROF-053).
    pub type_id: RuntimeTypeId,
    /// How many of the references that the runtime tells are from this object. They follow those of the object before.
    pub reference_count: u64,
}
