//! The [`RegionPlace`] type.

use std::sync::Arc;

use crate::RegionName;

/// The most `#region` blocks inside each other of which the innermost is still told apart (EDITOR-152).
pub const DEEPEST_REGION_PLACE: usize = 32;

/// Where a `#region` block is in its file, told without lines, so that it is found again after edits elsewhere: its name with those of the `#region` blocks
/// around it (EDITOR-152).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionPlace(Arc<[RegionName]>);

impl RegionPlace {
    /// Creates the place of a block with the last of `names` inside of the blocks with the others, the outermost first. Returns `None` without a name, and
    /// with more than [`DEEPEST_REGION_PLACE`].
    pub fn try_new(names: Vec<RegionName>) -> Option<Self> {
        (1..=DEEPEST_REGION_PLACE).contains(&names.len()).then(|| Self(names.into()))
    }

    /// Returns the names, the outermost first and that of the block itself last.
    pub fn names(&self) -> &[RegionName] {
        &self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/region_place.rs"]
mod tests;
