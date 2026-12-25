//! The [`TraceEnd`] type.

/// Why nothing more is read from a runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceEnd {
    /// The runtime said that it has told everything.
    Finished,
    /// The connection or the process has ended.
    Closed,
    /// The runtime took longer than it may.
    Late,
    /// Nobody wants the numbers any more.
    Unwanted,
    /// What the runtime sent makes no sense, for this reason.
    Unreadable(&'static str),
}
