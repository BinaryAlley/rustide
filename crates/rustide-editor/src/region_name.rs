//! The [`RegionName`] type.

use std::sync::Arc;

/// How many characters of a name count (EDITOR-152).
const LONGEST_NAME: usize = 200;

/// The name of a `#region` block, and which one it is of those with the same name in the same block (EDITOR-152).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionName {
    /// The name, which is empty for a block without one.
    name: Arc<str>,
    /// Its number among those with the same name, counted from one.
    number: u32,
}

impl RegionName {
    /// Creates the name `name` of the block that is the one with `number`, counted from one, among those with this name. Of a long name the beginning counts.
    pub fn new(name: &str, number: u32) -> Self {
        Self { name: Arc::from(counted_part(name)), number }
    }

    /// Returns the name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the number among those with the same name, counted from one.
    pub const fn number(&self) -> u32 {
        self.number
    }
}

/// Returns the part of `name` that tells blocks apart: without the white space around it, and of a long name the beginning.
pub(crate) fn counted_part(name: &str) -> &str {
    let trimmed = name.trim();
    let end = trimmed.char_indices().nth(LONGEST_NAME).map_or(trimmed.len(), |(index, _)| index);
    trimmed.get(..end).unwrap_or(trimmed).trim_end()
}

#[cfg(test)]
#[path = "../tests/unit/region_name.rs"]
mod tests;
