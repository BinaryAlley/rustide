//! The [`CopyCondition`] type.

/// What the check of a copy that was left behind has found. Only a whole one may be offered as good (RECOVER-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyCondition {
    /// Everything in it is as it was written.
    Whole,
    /// Something in it is not as it was written.
    Damaged {
        /// What is wrong with it.
        reason: String,
    },
    /// A newer Rustide wrote it, in a way that this one cannot read (RECOVER-031).
    Newer,
    /// It cannot be read at the moment (RECOVER-032).
    Unreadable {
        /// The operating system's reason.
        reason: String,
    },
}
