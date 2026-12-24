//! The [`ReadingNeeds`] type.

use crate::AgentPermission;

/// The permissions that an AI agent needs, all of them, before it is given something to read. Without any, everybody may read it.
///
/// What is made of several things that are kept from agents needs the permissions of them all ([`Self::and`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadingNeeds {
    /// The permissions, sorted by their names, each once.
    permissions: Vec<&'static AgentPermission>,
}

impl ReadingNeeds {
    /// Returns whether everybody may read it.
    pub const fn is_empty(&self) -> bool {
        self.permissions.is_empty()
    }

    /// Returns the permissions, sorted by their names.
    pub fn permissions(&self) -> impl Iterator<Item = &'static AgentPermission> {
        self.permissions.iter().copied()
    }

    /// Returns these needs and `others` together.
    #[must_use]
    pub fn and(mut self, others: impl Into<Self>) -> Self {
        self.permissions.extend(others.into().permissions);
        self.permissions.sort_by_key(|permission| permission.name);
        self.permissions.dedup();
        self
    }
}

impl From<Option<&'static AgentPermission>> for ReadingNeeds {
    fn from(permission: Option<&'static AgentPermission>) -> Self {
        Self { permissions: permission.into_iter().collect() }
    }
}

impl From<&Self> for ReadingNeeds {
    fn from(needs: &Self) -> Self {
        needs.clone()
    }
}

#[cfg(test)]
#[path = "../tests/unit/reading_needs.rs"]
mod tests;
