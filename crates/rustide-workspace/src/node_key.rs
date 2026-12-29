//! The [`NodeKey`] type.

use std::{fmt, path::Path, sync::Arc};

/// Identifies a node across trees: the same file, folder or project has the same key in every tree built for the same
/// solution, so state such as which nodes are expanded survives a rebuild.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKey(Arc<str>);

impl NodeKey {
    /// Creates a key from its text.
    pub(crate) fn new(text: impl Into<Arc<str>>) -> Self {
        Self(text.into())
    }

    /// Returns the key of the project whose file is at `path`, spelled as the solution has it.
    pub fn of_project(path: &Path) -> Self {
        Self::new(format!("project|{}", path.to_string_lossy()))
    }

    /// Returns the key of the child named `segment` under this node.
    pub(crate) fn child(&self, segment: &str) -> Self {
        Self::new(format!("{}/{segment}", self.0))
    }

    /// Returns the key that this node has once the node `old` has the key `new`: the same for `old` itself, and one below `new` for what is below `old`.
    /// `None` when it is neither.
    #[must_use]
    pub fn after_rename(&self, old: &Self, new: &Self) -> Option<Self> {
        let rest = self.0.strip_prefix(old.as_str())?;
        (rest.is_empty() || rest.starts_with('/')).then(|| Self::new(format!("{}{rest}", new.0)))
    }

    /// Returns the text of the key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NodeKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for NodeKey {
    /// Takes a key's text back as the key, such as a key an agent read from the Solution Explorer's state.
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

#[cfg(test)]
#[path = "../tests/unit/node_key.rs"]
mod tests;
