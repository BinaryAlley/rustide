//! The [`Expansion`] type.

use std::{collections::HashSet, sync::Arc};

use rustide_workspace::NodeKey;

/// Which nodes of a tree are expanded. It names them by key, so it holds for every later snapshot of the same solution, and nodes that go away and come back
/// are expanded as they were.
///
/// A copy shares the keys until one of the two changes.
#[derive(Debug, Clone)]
pub(crate) enum Expansion {
    /// Only these nodes are expanded, as in the full tree, which starts collapsed.
    Only(Arc<HashSet<NodeKey>>),
    /// Every node but these is expanded, as in the results of a search, which start fully expanded (SESEARCH-051).
    AllBut(Arc<HashSet<NodeKey>>),
}

impl Expansion {
    /// Returns the expansion of a tree with every node collapsed.
    pub(crate) fn none() -> Self {
        Self::Only(Arc::default())
    }

    /// Returns the expansion of a tree with every node expanded.
    pub(crate) fn all() -> Self {
        Self::AllBut(Arc::default())
    }

    /// Returns whether the node whose key is `key` is expanded.
    pub(crate) fn is_expanded(&self, key: &NodeKey) -> bool {
        match self {
            Self::Only(expanded) => expanded.contains(key),
            Self::AllBut(collapsed) => !collapsed.contains(key),
        }
    }

    /// Returns the nodes that are expanded in a tree that starts collapsed, and none for one that starts expanded.
    pub(crate) fn expanded_keys(&self) -> Arc<HashSet<NodeKey>> {
        match self {
            Self::Only(expanded) => Arc::clone(expanded),
            Self::AllBut(_) => Arc::default(),
        }
    }

    /// Expands the nodes whose keys are `keys` beside those that are expanded already.
    pub(crate) fn expand_further(&mut self, keys: Arc<HashSet<NodeKey>>) {
        match self {
            Self::Only(expanded) if expanded.is_empty() => *expanded = keys,
            Self::Only(expanded) => Arc::make_mut(expanded).extend(keys.iter().cloned()),
            Self::AllBut(collapsed) => Arc::make_mut(collapsed).retain(|key| !keys.contains(key)),
        }
    }

    /// Returns how many nodes this names: the expanded ones of a tree that starts collapsed, and the collapsed ones of a tree that starts expanded.
    pub(crate) fn listed_count(&self) -> usize {
        match self {
            Self::Only(keys) | Self::AllBut(keys) => keys.len(),
        }
    }

    /// Expands the node whose key is `key` when `is_expanded`, or collapses it otherwise.
    pub(crate) fn set_expanded(&mut self, key: &NodeKey, is_expanded: bool) {
        let (keys, is_listed) = match self {
            Self::Only(expanded) => (expanded, is_expanded),
            Self::AllBut(collapsed) => (collapsed, !is_expanded),
        };
        if keys.contains(key) == is_listed {
            return;
        }
        let keys = Arc::make_mut(keys);
        if is_listed {
            keys.insert(key.clone());
        } else {
            keys.remove(key);
        }
    }

    /// Lets everything at and below the node `old` be expanded or not at and below `new` too, as it gets that key once a later snapshot has its new name, and
    /// returns the keys there that changed. What was known below `new` before is forgotten.
    pub(crate) fn follow_rename(&mut self, old: &NodeKey, new: &NodeKey) -> Vec<NodeKey> {
        let (Self::Only(keys) | Self::AllBut(keys)) = self;
        let mut changed: Vec<NodeKey> = keys.iter().filter(|key| key.after_rename(new, new).is_some()).cloned().collect();
        let followed: Vec<NodeKey> = keys.iter().filter_map(|key| key.after_rename(old, new)).collect();
        if changed.is_empty() && followed.is_empty() {
            return changed;
        }
        let keys = Arc::make_mut(keys);
        for key in &changed {
            keys.remove(key);
        }
        keys.extend(followed.iter().cloned());
        changed.extend(followed);
        changed
    }

    /// Returns the keys of the nodes that may be expanded in only one of `self` and `earlier`, the expansion this one was made from, or `None` when everything
    /// was collapsed in between.
    pub(crate) fn changes_since(&self, earlier: &Self) -> Option<Vec<NodeKey>> {
        let ((Self::Only(keys), Self::Only(earlier_keys)) | (Self::AllBut(keys), Self::AllBut(earlier_keys))) = (self, earlier) else { return None };
        if Arc::ptr_eq(keys, earlier_keys) {
            return Some(Vec::new());
        }
        Some(keys.symmetric_difference(earlier_keys).cloned().collect())
    }
}

#[cfg(test)]
#[path = "../tests/unit/expansion.rs"]
mod tests;
