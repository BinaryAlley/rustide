//! The [`Severity`] type.

/// How serious a message of a tool is, the most serious first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Something that is wrong and made the work fail.
    Error,
    /// Something that is probably wrong.
    Warning,
    /// Something worth knowing.
    Message,
}
