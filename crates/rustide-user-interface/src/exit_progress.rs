//! The [`ExitProgress`] type.

/// How far Rustide is on its way out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExitProgress {
    /// Rustide runs. Nobody has exited it yet.
    #[default]
    Running,
    /// Rustide is exiting: it starts nothing new, and features finish what must not be cut off.
    Finishing,
    /// Nothing is waited for any more, and the process ends.
    Ended,
}
