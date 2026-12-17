//! The [`NodeKey`] type.

use std::{fmt, sync::Arc};

/// Identifies a node across trees: the same file, folder or project has the same key in every tree built for the same
/// solution, so state such as which nodes are expanded survives a rebuild.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKey(Arc<str>);

impl NodeKey {
    /// Creates a key from its text.
    pub(crate) fn new(text: impl Into<Arc<str>>) -> Self {
        Self(text.into())
    }

    /// Returns the key of the child named `segment` under this node.
    pub(crate) fn child(&self, segment: &str) -> Self {
        Self::new(format!("{}/{segment}", self.0))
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
