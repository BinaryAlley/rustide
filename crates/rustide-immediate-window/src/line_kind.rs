//! The [`LineKind`] type.

/// What a line of the sheet is (IMMEDIATE-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LineKind {
    /// What was run.
    Input,
    /// What the program gave.
    Answer,
    /// Why an input was refused: the debugger's words, or ours for what it must not get (DEBUGRUN-151).
    Error,
    /// A sentence of Rustide's own.
    Message,
}

impl LineKind {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Answer => "answer",
            Self::Error => "error",
            Self::Message => "message",
        }
    }
}
