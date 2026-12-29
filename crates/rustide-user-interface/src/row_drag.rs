//! The [`RowDrag`] type: a row of a list with columns that the user drags to another place (VARIABLES-085, VARIABLES-132).

use gpui::{Pixels, Point, px};

use crate::{ListRows, pointer_capture::DRAG_THRESHOLD, to_float};

/// Where a dragged row lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowLanding<K> {
    /// Before this row.
    Before(K),
    /// Behind the last one that can be moved.
    Last,
}

/// How far the drag of a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowDragStep<K> {
    /// The pointer has hardly moved, so that releasing the button is a click.
    Pressed,
    /// The row follows the pointer. Without a landing it would stay where it is.
    Moving(Option<RowLanding<K>>),
}

/// A row on which the user holds the button down.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowDrag<K> {
    /// The row.
    key: K,
    /// Where the button was pressed.
    start: Point<Pixels>,
    /// How far the drag is.
    step: RowDragStep<K>,
}

impl<K: Copy + Eq> RowDrag<K> {
    /// Creates the drag of the row `key`, on which the button was pressed at `start`.
    pub(crate) const fn new(key: K, start: Point<Pixels>) -> Self {
        Self { key, start, step: RowDragStep::Pressed }
    }

    /// Returns the row.
    pub(crate) const fn key(&self) -> K {
        self.key
    }

    /// Returns where the row lands when the button is released now, or `None` when it stays where it is.
    pub(crate) const fn landing(&self) -> Option<RowLanding<K>> {
        match self.step {
            RowDragStep::Pressed => None,
            RowDragStep::Moving(landing) => landing,
        }
    }

    /// Follows the pointer to `position`, which is `distance` rows below the top of the first one of `rows`, and returns whether anything has changed.
    pub(crate) fn move_to<R: ListRows<Key = K>>(&mut self, position: Point<Pixels>, distance: f32, rows: &R) -> bool {
        let way = position - self.start;
        if self.step == RowDragStep::Pressed && way.x.abs().max(way.y.abs()) < px(DRAG_THRESHOLD) {
            return false;
        }
        let next = RowDragStep::Moving(landing_of(rows, self.key, distance));
        let is_other = next != self.step;
        self.step = next;
        is_other
    }

    /// Returns the drag as it goes on with `rows` in place of the ones before, or `None` when the row cannot be moved any more.
    pub(crate) fn with_rows<R: ListRows<Key = K>>(mut self, rows: &R) -> Option<Self> {
        rows.position(self.key).filter(|_| rows.can_be_moved(self.key))?;
        if let Some(RowLanding::Before(other)) = self.landing()
            && rows.position(other).is_none()
        {
            self.step = RowDragStep::Moving(None);
        }
        Some(self)
    }
}

/// Returns where the row `key` of `rows` lands with the pointer `distance` rows below the top of the first one, or `None` when it stays where it is. A row that
/// can be moved and what stands below it are one piece, and the nearer end of the piece under the pointer counts.
fn landing_of<R: ListRows>(rows: &R, key: R::Key, distance: f32) -> Option<RowLanding<R::Key>> {
    let count = rows.row_count();
    let movable = |position: &usize| rows.key_at(*position).is_some_and(|other| rows.can_be_moved(other));
    let starts: Vec<usize> = (0..count).filter(movable).collect();
    let own = starts.iter().position(|start| rows.key_at(*start) == Some(key))?;
    // The last piece ends before a row at the end that belongs to none, such as the empty one of a list that can be added to.
    let end = if count.checked_sub(1).is_some_and(|last| rows.stands_behind_all(last)) { count.saturating_sub(1) } else { count };
    let middle_of = |index: usize| {
        let (start, next) = (starts.get(index).copied().unwrap_or(end), starts.get(index.saturating_add(1)).copied().unwrap_or(end));
        to_float(start.saturating_add(next)) / 2.0
    };
    let target = (0..starts.len()).find(|index| distance < middle_of(*index)).unwrap_or(starts.len());
    if target == own || target == own.saturating_add(1) {
        return None;
    }
    Some(starts.get(target).and_then(|start| rows.key_at(*start)).map_or(RowLanding::Last, RowLanding::Before))
}
