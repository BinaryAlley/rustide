//! The [`ListRows`] trait.

use std::hash::Hash;

/// The rows of a list at one moment, each with a key that stays the same when rows come, go and move. [`crate::ListSelection`] and [`crate::ColumnList`] work
/// with any list that has them.
///
/// Both keep the rows they were given last, and ask them in every frame. So a clone shares what it can, and neither a clone nor any answer may take longer the
/// more rows there are.
pub trait ListRows: Clone + Send + 'static {
    /// What tells a row apart from every other, now and later. The key of a row that is gone is never given to another one.
    type Key: Copy + Eq + Hash + Send + 'static;

    /// Returns how many rows there are.
    fn row_count(&self) -> usize;

    /// Returns the key of the row at `position`, counted from 0, or `None` past the last one.
    fn key_at(&self, position: usize) -> Option<Self::Key>;

    /// Returns where the row `key` is, or `None` when it is not among the rows.
    fn position(&self, key: Self::Key) -> Option<usize>;

    /// Returns whether the row `key` can be selected. Clicks leave one alone that cannot, and the keys go on to the next one behind it on their way.
    fn can_be_selected(&self, _key: Self::Key) -> bool {
        true
    }

    /// Returns the row that the row `key` is a part of, which is itself for most. A click on a further line of a row is a click on that row, and it has the
    /// fill of the selection when that row is selected.
    fn part_of(&self, key: Self::Key) -> Self::Key {
        key
    }

    /// Returns whether the user can drag the row `key` to another place in the list, before or behind another such row. What stands below it up to the next one
    /// goes with it, as the members below a value do ([`crate::ColumnListPointerEvent::RowDropped`]).
    fn can_be_moved(&self, _key: Self::Key) -> bool {
        false
    }

    /// Returns the text that the row `key` stands for when the user drags it out of the list and drops it on something that takes text
    /// ([`crate::text_drop_area`]), or `None` when it stands for none. The row stays where it is. A row that cannot be moved can be dragged for this alone.
    fn dragged_text(&self, _key: Self::Key) -> Option<String> {
        None
    }

    /// Returns whether the row at `position`, the last one, stands behind all that can be moved and belongs to none of them.
    fn stands_behind_all(&self, _position: usize) -> bool {
        false
    }

    /// Returns the position of the row whose text is the widest, about, for a list that shows its rows as text ([`crate::ColumnListLook::Text`]), or `None`
    /// when none may be wider than the list.
    fn widest_row(&self) -> Option<usize> {
        None
    }
}
