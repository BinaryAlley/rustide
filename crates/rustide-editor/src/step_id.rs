//! The [`StepId`] type.

/// Which step of a document's history: no other step of that history, earlier or later, undone or not, has the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepId(pub(crate) u64);
