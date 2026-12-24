//! The [`CommandArguments`] type.

use std::collections::BTreeMap;

use crate::Guarded;

/// The inputs a command is run with, by parameter name. A command run from a menu or a key has none.
///
/// A value can be one that is kept from AI agents, when a feature hands on a text that it took from something sensitive ([`Self::with_guarded`]). Only
/// [`Self::guarded`] returns such a value. For [`Self::get`] it is not there, so a command that knows nothing of guarded values does nothing with it rather
/// than tell it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandArguments {
    /// The values, by parameter name.
    values: BTreeMap<String, Guarded<String>>,
}

impl CommandArguments {
    /// Returns the arguments with `name` set to `value`, which everybody may read.
    #[must_use]
    pub fn with(self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.with_guarded(name, Guarded::open(value.into()))
    }

    /// Returns the arguments with `name` set to `value`, which goes on with what an agent needs to read it.
    #[must_use]
    pub fn with_guarded(mut self, name: impl Into<String>, value: Guarded<String>) -> Self {
        self.values.insert(name.into(), value);
        self
    }

    /// Returns the value of `name`, if given and not kept from agents.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.guarded(name).filter(|value| value.needs().is_empty()).map(|value| value.unguarded().as_str())
    }

    /// Returns the value of `name`, if given, with what an agent needs to read it.
    pub fn guarded(&self, name: &str) -> Option<&Guarded<String>> {
        self.values.get(name)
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
        Self { values: iterator.into_iter().map(|(name, value)| (name, Guarded::open(value))).collect() }
    }
}

#[cfg(test)]
#[path = "../tests/unit/command_arguments.rs"]
mod tests;
