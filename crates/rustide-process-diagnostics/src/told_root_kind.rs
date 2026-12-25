//! The [`ToldRootKind`] type.

/// Where a .NET runtime has found a root (MEMPROF-058). Static fields are told by themselves, as [`ToldStaticField`](crate::ToldStaticField).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToldRootKind {
    /// A local variable or a parameter of a method that runs.
    LocalVariable,
    /// The queue of objects that wait for their finalizer.
    Finalizer,
    /// A handle, by which code outside of .NET holds an object.
    Handle,
    /// Something else.
    Other,
}

impl ToldRootKind {
    /// Returns the kind that a runtime numbers `number`.
    pub(crate) const fn from_number(number: u8) -> Self {
        match number {
            0 => Self::LocalVariable,
            1 => Self::Finalizer,
            2 => Self::Handle,
            _ => Self::Other,
        }
    }
}
