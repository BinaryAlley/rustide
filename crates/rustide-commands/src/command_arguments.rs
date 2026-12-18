//! The [`CommandArguments`] type.

use std::collections::BTreeMap;

/// The inputs a command is run with, by parameter name. A command run from a menu or a key has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandArguments {
    /// The values, by parameter name.
    values: BTreeMap<String, String>,
}

impl CommandArguments {
    /// Returns the arguments with `name` set to `value`.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(name.into(), value.into());
        self
    }

    /// Returns the value of `name`, if given.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// Returns whether no argument is given.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Returns the names of the given arguments, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }
}

impl FromIterator<(String, String)> for CommandArguments {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iterator: I) -> Self {
        Self { values: iterator.into_iter().collect() }
    }
}

#[cfg(test)]
#[path = "../tests/unit/command_arguments.rs"]
mod tests;
