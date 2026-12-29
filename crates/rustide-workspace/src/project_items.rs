//! The [`ProjectItems`] type.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use rustide_host_protocol::ProjectItem;
use rustide_platform::PathSet;

/// The items of a loaded project: those that were evaluated, followed by those that were added since.
///
/// It never changes. A list with more items shares those that it was made from, so that making one takes as long as there are new items, however many the
/// project has.
#[derive(Debug, Clone)]
pub struct ProjectItems {
    /// The items in the groups that they came in: the evaluated ones, then those of each addition. Reading the project again makes one group of them.
    groups: Vec<Arc<ItemGroup>>,
}

/// Items that came together.
#[derive(Debug)]
struct ItemGroup {
    /// The items.
    items: Vec<ProjectItem>,
    /// Their paths, once somebody looked one up.
    paths: OnceLock<PathSet>,
}

impl ProjectItems {
    /// Creates the list of the items `evaluated`.
    pub(crate) fn new(evaluated: Vec<ProjectItem>) -> Self {
        Self { groups: vec![Arc::new(ItemGroup::new(evaluated))] }
    }

    /// Returns the items, the evaluated ones first.
    pub fn iter(&self) -> impl Iterator<Item = &ProjectItem> {
        self.groups.iter().flat_map(|group| &group.items)
    }

    /// Returns how many items there are.
    pub fn len(&self) -> usize {
        self.groups.iter().map(|group| group.items.len()).sum()
    }

    /// Returns whether there are no items.
    pub fn is_empty(&self) -> bool {
        self.groups.iter().all(|group| group.items.is_empty())
    }

    /// Returns the items that came last: those of the latest addition, or the evaluated ones when nothing was added since.
    pub fn latest(&self) -> &[ProjectItem] {
        self.groups.last().map_or_default(|group| group.items.as_slice())
    }

    /// Returns these items followed by `added`.
    pub(crate) fn with(&self, added: Vec<ProjectItem>) -> Self {
        let mut groups = self.groups.clone();
        groups.push(Arc::new(ItemGroup::new(added)));
        Self { groups }
    }

    /// Returns whether an item has the path `path`, however it is spelled. The first time it collects the paths, unless [`Self::collect_paths`] did.
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.groups.iter().any(|group| group.paths().contains(path))
    }

    /// Collects the paths for [`Self::contains`], which takes time that grows with the project, so it belongs on a background thread. Every list that shares
    /// the items has them then.
    pub(crate) fn collect_paths(&self) {
        for group in &self.groups {
            group.paths();
        }
    }
}

impl Eq for ProjectItems {}

impl PartialEq for ProjectItems {
    /// Compares the items. In which groups they came makes no difference.
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl ItemGroup {
    /// Creates the group of `items`.
    const fn new(items: Vec<ProjectItem>) -> Self {
        Self { items, paths: OnceLock::new() }
    }

    /// Returns the paths of the items, collecting them the first time.
    fn paths(&self) -> &PathSet {
        self.paths.get_or_init(|| self.items.iter().map(|item| PathBuf::from(&item.path)).collect())
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_items.rs"]
mod tests;
