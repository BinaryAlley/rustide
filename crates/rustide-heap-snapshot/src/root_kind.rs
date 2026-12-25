//! The [`RootKind`] type.

/// What kind of thing outside of the heap refers to an object (MEMPROF-058). When several hold the same object, they are told in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RootKind {
    /// A local variable of a method that runs.
    LocalVariable,
    /// A static field.
    StaticField,
    /// A static field that each thread has for itself.
    ThreadStaticField,
    /// A handle.
    Handle,
    /// A handle that also keeps the object at its address.
    PinningHandle,
    /// A handle that holds the object as long as somebody outside counts on it.
    CountedHandle,
    /// The object waits for its finalizer.
    Finalizer,
    /// Anything else that the runtime tells.
    Other,
    /// A weak handle, which holds nothing and is no root.
    WeakHandle,
}

impl RootKind {
    /// Returns whether a root of this kind keeps its object from being freed.
    pub fn holds(self) -> bool {
        self != Self::WeakHandle
    }
}
