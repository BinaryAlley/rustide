//! The [`RowOrder`], [`TreeOrder`] and [`TreeRow`] types.

use std::{collections::HashMap, sync::Arc};

use rustide_user_interface::RowExpansion;

use crate::{numbers::to_place, ordered_keys::OrderedKeys, table_rows::RowKey};

/// The order of the rows of a table. A clone costs nothing.
#[derive(Debug, Clone)]
pub(crate) enum RowOrder {
    /// One below the other, by their numbers. There can be millions.
    Flat(OrderedKeys),
    /// Those of a tree, of which only the opened ones are there.
    Tree(TreeOrder),
}

/// The rows of a tree from top to bottom.
#[derive(Debug, Clone, Default)]
pub(crate) struct TreeOrder {
    /// The rows.
    rows: Arc<[TreeRow]>,
    /// Their places.
    places: Arc<HashMap<RowKey, usize>>,
}

/// A row of a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeRow {
    /// Its key.
    pub(crate) key: RowKey,
    /// How many rows it is under.
    pub(crate) level: usize,
    /// Whether it has rows below it, and whether they are shown.
    pub(crate) expansion: RowExpansion,
}

impl TreeOrder {
    /// Creates the order that begins with `top`. `expansion` says how a row is folded, and `children` gives the sorted rows below one that is open.
    pub(crate) fn new(top: Vec<RowKey>, expansion: impl Fn(RowKey) -> RowExpansion, children: impl Fn(RowKey) -> Vec<RowKey>) -> Self {
        let mut rows = Vec::new();
        let mut waiting: Vec<(RowKey, usize)> = top.into_iter().rev().map(|key| (key, 0)).collect();
        while let Some((key, level)) = waiting.pop() {
            let folding = expansion(key);
            rows.push(TreeRow { key, level, expansion: folding });
            if folding == RowExpansion::Expanded {
                waiting.extend(children(key).into_iter().rev().map(|child| (child, level.saturating_add(1))));
            }
        }
        let places = rows.iter().enumerate().map(|(place, row)| (row.key, place)).collect();
        Self { rows: rows.into(), places: Arc::new(places) }
    }

    /// Returns the row at `place`.
    pub(crate) fn row(&self, place: usize) -> Option<TreeRow> {
        self.rows.get(place).copied()
    }

    /// Returns the row that the row `key` is under.
    pub(crate) fn parent_of(&self, key: RowKey) -> Option<RowKey> {
        let place = *self.places.get(&key)?;
        let level = self.row(place)?.level.checked_sub(1)?;
        self.rows.get(..place)?.iter().rev().find(|row| row.level == level).map(|row| row.key)
    }
}

impl RowOrder {
    /// Returns how many rows there are.
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Flat(keys) => keys.len(),
            Self::Tree(tree) => tree.rows.len(),
        }
    }

    /// Returns the key of the row at `place`, where `key` makes one of the number of a row that is in no tree.
    pub(crate) fn key_at(&self, place: usize, key: impl Fn(u32) -> RowKey) -> Option<RowKey> {
        match self {
            Self::Flat(keys) => keys.key_at(place).map(key),
            Self::Tree(tree) => tree.row(place).map(|row| row.key),
        }
    }

    /// Returns the place of the row `key`, whose number is `number`.
    pub(crate) fn place_of(&self, key: RowKey, number: u32) -> Option<usize> {
        match self {
            Self::Flat(keys) => keys.place_of(number),
            Self::Tree(tree) => tree.places.get(&key).copied(),
        }
    }

    /// Returns the tree, if it is one.
    pub(crate) const fn tree(&self) -> Option<&TreeOrder> {
        match self {
            Self::Flat(_) => None,
            Self::Tree(tree) => Some(tree),
        }
    }
}

impl Default for RowOrder {
    fn default() -> Self {
        Self::Flat(OrderedKeys::default())
    }
}

/// Returns the item of `items` with the number `number`.
pub(crate) fn numbered<T>(items: &[T], number: u32) -> Option<&T> {
    items.get(to_place(number))
}

#[cfg(test)]
#[path = "../tests/unit/row_order.rs"]
mod tests;
