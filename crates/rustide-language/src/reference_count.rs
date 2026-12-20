//! The [`ReferenceCount`] type.

/// How often something is used, as far as it was counted (REFHINT-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceCount {
    /// The number of places, at most the limit that was asked for.
    pub count: u32,
    /// Whether there are more.
    pub has_more: bool,
}
