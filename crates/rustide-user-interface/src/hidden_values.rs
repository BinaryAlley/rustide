//! The [`HiddenValues`] type: which values of a column the user unchecked in its [`crate::ValueFilterList`].

use std::{borrow::Borrow, collections::HashSet, hash::Hash, sync::Arc};

/// The hidden values of a column. A value that comes later is shown, because only these are hidden. Hiding or showing one costs the same after very many were
/// hidden together, because these are never copied for it. A clone shares them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenValues<V: Eq + Hash> {
    /// Those that were hidden together with all others that there were.
    together: Arc<HashSet<V>>,
    /// Those of them that were shown again since.
    shown_again: Arc<HashSet<V>>,
    /// Those that were hidden one by one, and are in neither of the others.
    single: Arc<HashSet<V>>,
}

impl<V: Eq + Hash> Default for HiddenValues<V> {
    fn default() -> Self {
        Self { together: Arc::default(), shown_again: Arc::default(), single: Arc::default() }
    }
}

impl<V: Eq + Hash + Clone> HiddenValues<V> {
    /// Returns whether no value is hidden.
    pub fn is_empty(&self) -> bool {
        self.single.is_empty() && self.together.len() == self.shown_again.len()
    }

    /// Returns whether `value` is hidden.
    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        V: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.single.contains(value) || (self.together.contains(value) && !self.shown_again.contains(value))
    }

    /// Hides `value`.
    pub fn hide(&mut self, value: V) {
        if self.together.contains(&value) {
            Arc::make_mut(&mut self.shown_again).remove(&value);
        } else {
            Arc::make_mut(&mut self.single).insert(value);
        }
    }

    /// Shows `value`.
    pub fn show(&mut self, value: V) {
        Arc::make_mut(&mut self.single).remove(&value);
        if self.together.contains(&value) {
            Arc::make_mut(&mut self.shown_again).insert(value);
        }
    }

    /// Hides `values`, which are all that there are, and leaves those hidden that are.
    pub fn hide_all(&mut self, values: impl Iterator<Item = V>) {
        let mut all: HashSet<V> = values.collect();
        all.extend(self.single.iter().chain(self.together.difference(&self.shown_again)).cloned());
        *self = Self { together: Arc::new(all), ..Self::default() };
    }
}

#[cfg(test)]
#[path = "../tests/unit/hidden_values.rs"]
mod tests;
