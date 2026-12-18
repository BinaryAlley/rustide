//! The [`CompletionTrigger`] type.

/// What made the editor ask for a completion list (COMPLETION-001 to COMPLETION-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionTrigger {
    /// The user asked for the list: Complete Word or List Members.
    Invoked,
    /// The user typed this character just before the caret.
    Typed(char),
}
