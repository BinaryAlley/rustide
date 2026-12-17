//! The [`SavePoint`] type.

/// Where in the undo history a save started: the document is unmodified while the history is back at that point,
/// even if it was edited while the save ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SavePoint(pub(crate) Option<u64>);
