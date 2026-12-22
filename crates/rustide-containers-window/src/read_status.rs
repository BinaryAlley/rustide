//! The [`ReadStatus`] type.

/// How far the reading of something from the container engine is (CONTAINERS-121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ReadStatus {
    /// Nothing was asked for yet.
    #[default]
    NotRead,
    /// The client runs.
    Reading,
    /// The client answered and its answer is shown.
    Read,
    /// The client gave nothing to show.
    Failed,
}

impl ReadStatus {
    /// Returns the name that the states give it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::NotRead => "not-read",
            Self::Reading => "reading",
            Self::Read => "read",
            Self::Failed => "failed",
        }
    }
}
