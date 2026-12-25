//! The [`ToldRoot`] type.

use crate::{ObjectAddress, RuntimeMethodId, ToldRootKind};

/// Something outside of the heap that holds an object, as a .NET runtime tells of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "these are the marks that the runtime gives a root, each of which can come with each other one")]
pub struct ToldRoot {
    /// The object. For an interior root this can be an address inside of it.
    pub object: ObjectAddress,
    /// Where the runtime has found the root.
    pub kind: ToldRootKind,
    /// Whether the object cannot be moved because of it.
    pub is_pinning: bool,
    /// Whether it does not keep the object from being collected.
    pub is_weak: bool,
    /// Whether it can lead into the middle of the object.
    pub is_interior: bool,
    /// Whether it holds the object only as long as somebody outside of .NET counts it as used.
    pub is_counted: bool,
    /// The method of a local variable, if the runtime tells it.
    pub method: Option<RuntimeMethodId>,
}
