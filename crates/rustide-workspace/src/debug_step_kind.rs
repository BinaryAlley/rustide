//! The [`DebugStepKind`] type.

/// How far a step lets the paused program run (DEBUGRUN-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugStepKind {
    /// To the next statement, into a method that the current statement calls.
    Into,
    /// To the next statement of the current method, over the methods that the current statement calls.
    Over,
    /// Until the current method returns.
    Out,
}
