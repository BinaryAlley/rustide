//! The [`AgentPermission`] type.

/// Something dangerous that AI agents may do only after the user has turned it on by hand (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentPermission {
    /// The name, which no other permission has, such as `Run Programs`.
    pub name: &'static str,
    /// What agents may do with it and what the risk is, in sentences.
    pub description: &'static str,
}
