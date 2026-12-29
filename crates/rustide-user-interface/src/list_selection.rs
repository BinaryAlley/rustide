//! The [`ListSelection`] and [`SelectionChange`] types.

use std::{collections::HashSet, fmt, mem, ops::Range};

use crate::ListRows;

/// What selecting a row does with the rows selected before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionChange {
    /// The row is the only one selected then, as after a click.
    Only,
    /// The others stay as they are and the row itself turns around, as with Ctrl.
    Toggle,
    /// All rows from the one last selected without this, up to the row, are the only ones selected then, as with Shift.
    Range,
}

impl SelectionChange {
    /// Every change, in the order automation names them.
    const ALL: [Self; 3] = [Self::Only, Self::Toggle, Self::Range];

    /// Returns the name automation writes it with: `only`, `toggle` or `range`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Only => "only",
            Self::Toggle => "toggle",
            Self::Range => "range",
        }
    }

    /// Returns the change named `name`, as [`Self::name`] writes it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|change| change.name() == name)
    }
}

/// Which rows of a list are selected: none, one or several (ERRORLIST-025).
///
/// It belongs to the list's owner, outside any window, so that commands work on it headless; [`crate::ColumnList`] draws it. A selected row stays selected when
/// other rows come and go and when it moves. A row that is gone is not selected any more, and a new one never is, also after all were selected.
///
/// No change and no question but those for all selected rows takes longer the more rows there are or are selected: the selection is a range of the rows as they
/// were when it was made, with those rows that were turned around one by one since. That is why it keeps those rows. When it lets go of them it returns them,
/// so that its owner can free them off the user interface thread ([`crate::drop_in_background`]).
pub struct ListSelection<R: ListRows> {
    /// The rows as they were when [`Self::range`] was selected, or `None` when no range is.
    rows: Option<R>,
    /// The range selected among [`Self::rows`].
    range: Range<usize>,
    /// The rows that were turned around since: those in the range are not selected, the others are.
    turned: HashSet<R::Key>,
    /// How many rows were selected when the selection changed last.
    count: usize,
    /// The row that a range starts from: the one last selected in another way.
    anchor: Option<R::Key>,
    /// The row that was selected or turned around last, from which the keys go on.
    current: Option<R::Key>,
}

impl<R: ListRows> Default for ListSelection<R> {
    fn default() -> Self {
        Self { rows: None, range: 0..0, turned: HashSet::new(), count: 0, anchor: None, current: None }
    }
}

impl<R: ListRows> fmt::Debug for ListSelection<R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ListSelection").field("range", &self.range).field("turned", &self.turned.len()).finish_non_exhaustive()
    }
}

impl<R: ListRows> ListSelection<R> {
    /// Returns whether the row `key` is selected.
    pub fn contains(&self, key: R::Key) -> bool {
        self.is_in_range(key) != self.turned.contains(&key)
    }

    /// Returns the row that the keys go on from: the one that was selected last, when it is still among `rows` and anything is selected.
    pub fn current(&self, rows: &R) -> Option<R::Key> {
        self.current.filter(|key| self.count > 0 && rows.position(*key).is_some())
    }

    /// Returns the row that a command without a row acts on: the one that was selected last, when it still is and is among `rows`.
    pub fn current_selected(&self, rows: &R) -> Option<R::Key> {
        self.current(rows).filter(|key| self.contains(*key))
    }

    /// Returns how many rows were selected when the selection changed last. Some of them may be gone since.
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Returns the rows that are selected, in no particular order. Those that are gone since can be among them.
    pub fn keys(&self) -> impl Iterator<Item = R::Key> {
        let in_range = self.rows.iter().flat_map(|rows| self.range.clone().filter_map(|position| rows.key_at(position)));
        in_range.filter(|key| !self.turned.contains(key)).chain(self.turned.iter().copied().filter(|key| !self.is_in_range(*key)))
    }

    /// Returns where the selected rows are among `rows`, from the top down. Those that are gone are left out.
    pub fn positions(&self, rows: &R) -> Vec<usize> {
        let mut positions: Vec<usize> = self.keys().filter_map(|key| rows.position(key)).collect();
        positions.sort_unstable();
        positions
    }

    /// Selects the row `key` of `rows` in the way `change` says, and returns the rows that the selection let go of. A range whose start is gone holds only the
    /// row itself.
    #[must_use = "the rows may be many, so they are dropped off the user interface thread"]
    pub fn select(&mut self, rows: &R, key: R::Key, change: SelectionChange) -> Option<R> {
        match change {
            SelectionChange::Only => self.select_only(key),
            SelectionChange::Toggle => {
                self.count = if self.contains(key) { self.count.saturating_sub(1) } else { self.count.saturating_add(1) };
                if !self.turned.remove(&key) {
                    self.turned.insert(key);
                }
                self.anchor = Some(key);
                self.current = Some(key);
                None
            }
            SelectionChange::Range => {
                let ends = self.anchor.and_then(|anchor| rows.position(anchor)).zip(rows.position(key));
                let Some((start, end)) = ends else { return self.select_only(key) };
                self.current = Some(key);
                self.select_range(rows, start.min(end)..start.max(end).saturating_add(1))
            }
        }
    }

    /// Selects all of `rows` but those at the top and at the bottom that cannot be selected ([`ListRows::can_be_selected`]), and returns the rows that the
    /// selection let go of. A row that cannot be selected is selected with those around it, also by [`SelectionChange::Range`], so an owner that has such rows
    /// between others passes over them when it asks for [`Self::positions`].
    #[must_use = "the rows may be many, so they are dropped off the user interface thread"]
    pub fn select_all(&mut self, rows: &R) -> Option<R> {
        let is_selectable = |position: &usize| rows.key_at(*position).is_some_and(|key| rows.can_be_selected(key));
        let count = rows.row_count();
        let start = (0..count).find(is_selectable).unwrap_or(count);
        let end = (start..count).rev().find(is_selectable).map_or(start, |last| last.saturating_add(1));
        self.anchor = self.current(rows).or_else(|| rows.key_at(start));
        self.current = self.anchor;
        self.select_range(rows, start..end)
    }

    /// Selects nothing, and returns the rows that the selection let go of.
    #[must_use = "the rows may be many, so they are dropped off the user interface thread"]
    pub fn clear(&mut self) -> Option<R> {
        mem::take(self).rows
    }

    /// Selects the row `key` and no other.
    fn select_only(&mut self, key: R::Key) -> Option<R> {
        let replaced = self.clear();
        *self = Self { turned: HashSet::from([key]), count: 1, anchor: Some(key), current: Some(key), ..Self::default() };
        replaced
    }

    /// Selects the rows of `rows` in `range` and no others.
    fn select_range(&mut self, rows: &R, range: Range<usize>) -> Option<R> {
        self.turned.clear();
        self.count = range.len();
        self.range = range;
        self.rows.replace(rows.clone())
    }

    /// Returns whether the row `key` is in the range.
    fn is_in_range(&self, key: R::Key) -> bool {
        self.rows.as_ref().and_then(|rows| rows.position(key)).is_some_and(|position| self.range.contains(&position))
    }
}

#[cfg(test)]
#[path = "../tests/unit/list_selection.rs"]
mod tests;
