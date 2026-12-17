//! The [`ParameterKind`] type.

/// What a command parameter holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParameterKind {
    /// Any text, such as the key of a tree node.
    Text,
    /// A path on disk. Automation refuses paths outside the folders an agent was given (AGENTS.md rule 63).
    Path,
}
