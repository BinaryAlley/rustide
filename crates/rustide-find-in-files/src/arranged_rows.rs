//! The [`ArrangedRows`] type.

use std::{collections::HashMap, ops::Range};

use crate::group_tree::{GroupId, GroupTree, ResultPlace, RowGroup};

/// The rows of the results that fit the filters when they do not stand in the order of the search: in groups that unite files from everywhere
/// (FINDFILES-088).
///
/// Unlike [`crate::shown_rows::ShownRows`] they cannot grow, because a result that comes can belong anywhere. They are made anew then, which takes time for
/// many results, and finding a row takes time that grows with the logarithm of the number of groups.
#[derive(Debug, Default)]
pub(crate) struct ArrangedRows {
    /// The groups, in the order of their rows.
    groups: Vec<RowGroup>,
    /// The positions of the groups, by what they are.
    by_id: HashMap<GroupId, usize>,
    /// The shown results in the order of their rows.
    order: Vec<ResultPlace>,
    /// Where each result stands in `order`, by its position among all.
    places: Vec<Option<usize>>,
}

/// What a row is.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ArrangedRow<'rows> {
    /// A group.
    Group(&'rows RowGroup),
    /// A result, which is in so many groups.
    Result(ResultPlace, usize),
}

impl ArrangedRows {
    /// Creates the rows of `tree`, which has some of `result_count` results.
    pub(crate) fn new(tree: GroupTree, result_count: usize) -> Self {
        let (groups, order) = tree.into_rows();
        let mut places = vec![None; result_count];
        for (position, result) in order.iter().enumerate() {
            if let Some(place) = places.get_mut(result.position) {
                *place = Some(position);
            }
        }
        let by_id = groups.iter().enumerate().map(|(position, group)| (group.id, position)).collect();
        Self { groups, by_id, order, places }
    }

    /// Returns how many rows there are.
    pub(crate) const fn row_count(&self) -> usize {
        self.groups.len().saturating_add(self.order.len())
    }

    /// Returns what the row at `row` is, or `None` past the last one.
    pub(crate) fn at(&self, row: usize) -> Option<ArrangedRow<'_>> {
        let above = self.groups_above(row);
        if let Some((position, group)) = above.checked_sub(1).and_then(|position| Some((position, self.groups.get(position)?)))
            && position.saturating_add(group.start) == row
        {
            return Some(ArrangedRow::Group(group));
        }
        let position = row.checked_sub(above)?;
        Some(ArrangedRow::Result(*self.order.get(position)?, self.level_of(position)))
    }

    /// Returns the position of the row of the group `id`, if it has one.
    pub(crate) fn group_row(&self, id: GroupId) -> Option<usize> {
        let position = *self.by_id.get(&id)?;
        Some(position.saturating_add(self.groups.get(position)?.start))
    }

    /// Returns the position of the row of the result at `position` among all results, if it is shown.
    pub(crate) fn result_row(&self, position: usize) -> Option<usize> {
        let place = (*self.places.get(position)?)?;
        Some(place.saturating_add(self.groups.partition_point(|group| group.start <= place)))
    }

    /// Returns the position among the shown results of the first one in or behind the row at `row`, or how many are shown when there is none.
    pub(crate) fn result_in_or_behind(&self, row: usize) -> usize {
        match self.at(row) {
            Some(ArrangedRow::Group(group)) => group.start,
            Some(ArrangedRow::Result(..)) => row.saturating_sub(self.groups_above(row)),
            None => self.order.len(),
        }
    }

    /// Returns the result at `position` among the shown ones.
    pub(crate) fn result_at(&self, position: usize) -> Option<ResultPlace> {
        self.order.get(position).copied()
    }

    /// Returns the positions among the shown results of those around the one at `position` that are in the same file and stand together.
    pub(crate) fn same_file_around(&self, position: usize) -> Range<usize> {
        let Some(file) = self.result_at(position).map(|result| result.file) else { return position..position };
        let is_same = |result: &&ResultPlace| result.file == file;
        let (before, behind) = self.order.split_at_checked(position).unwrap_or_default();
        let (count_before, count_behind) = (before.iter().rev().take_while(is_same).count(), behind.iter().take_while(is_same).count());
        position.saturating_sub(count_before)..position.saturating_add(count_behind)
    }

    /// Returns how many groups have their rows at or above `row`.
    fn groups_above(&self, row: usize) -> usize {
        // The groups stand in the order of their rows, so that one at a higher position never has a row further up.
        let mut range = 0..self.groups.len();
        while range.start < range.end {
            let middle = range.start.midpoint(range.end);
            if self.groups.get(middle).is_some_and(|group| group.start.saturating_add(middle) <= row) {
                range.start = middle.saturating_add(1);
            } else {
                range.end = middle;
            }
        }
        range.start
    }

    /// Returns how many groups the result at `position` among the shown ones is in.
    fn level_of(&self, position: usize) -> usize {
        let mut above = self.groups.partition_point(|group| group.start <= position).checked_sub(1);
        while let Some(group) = above.and_then(|index| self.groups.get(index)) {
            if position < group.start.saturating_add(group.count) {
                return group.level.saturating_add(1);
            }
            above = group.parent;
        }
        0
    }
}

#[cfg(test)]
#[path = "../tests/unit/arranged_rows.rs"]
mod tests;
