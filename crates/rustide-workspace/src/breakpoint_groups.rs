//! The [`BreakpointGroups`] type.

use std::collections::BTreeMap;

use crate::breakpoint_words::group_name;

/// The names of the groups that the user puts breakpoints into, in the order of the alphabet (BREAKPOINT-066). Two names that differ only in their capitals are
/// one group, which is written as it was first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BreakpointGroups {
    /// The names as they are written, by the same in small letters.
    names: BTreeMap<String, String>,
}

impl BreakpointGroups {
    /// Returns whether there is no group.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Returns how many groups there are.
    pub fn count(&self) -> usize {
        self.names.len()
    }

    /// Returns the names in the order of the alphabet.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.values().map(String::as_str)
    }

    /// Returns how the group `name` is written, whatever the capitals of `name`, or `None` when there is no such group.
    pub fn find(&self, name: &str) -> Option<&str> {
        self.names.get(&name.trim().to_lowercase()).map(String::as_str)
    }

    /// Adds the group `name` unless it is there, and returns how it is written, or `None` when no group can be called that ([`group_name`]).
    pub fn add(&mut self, name: &str) -> Option<String> {
        let usable = group_name(name)?;
        Some(self.names.entry(usable.to_lowercase()).or_insert_with(|| usable.to_owned()).clone())
    }

    /// Removes the group `name`, and returns whether it was there.
    pub fn remove(&mut self, name: &str) -> bool {
        self.names.remove(&name.trim().to_lowercase()).is_some()
    }
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_groups.rs"]
mod tests;
