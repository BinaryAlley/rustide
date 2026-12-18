//! The [`OpenChildren`] type.

/// The children of a node that have rows below them, by their position among all its children, and how many rows those are.
///
/// Each child also holds the sum of the rows of a run of children that ends with it, as in a Fenwick tree. Finding a row among any number of children and
/// changing the rows below one take as many steps as that number has binary digits. Only a child that was not known before moves those after it. A child that
/// has no rows below it any more keeps its place for when it is expanded again.
#[derive(Debug, Clone, Default)]
pub(crate) struct OpenChildren {
    /// The children, in the order of their positions.
    children: Vec<OpenChild>,
    /// The number of rows below all of them.
    row_count: usize,
}

/// A child that has or had rows below it.
#[derive(Debug, Clone, Copy)]
struct OpenChild {
    /// Its position among all the node's children.
    position: usize,
    /// The number of rows below it.
    row_count: usize,
    /// The number of rows below it and the children before it in its run. The run of the child that is number `n`, counted from 1, has [`run_length`] of `n`
    /// children.
    run_row_count: usize,
}

impl OpenChildren {
    /// Adds the child at `position`, which is before those added so far, with `row_count` rows below it. [`OpenChildren::finish`] must follow the last one.
    pub(crate) fn add_before(&mut self, position: usize, row_count: usize) {
        self.children.push(OpenChild { position, row_count, run_row_count: 0 });
        self.row_count = self.row_count.saturating_add(row_count);
    }

    /// Makes the children that [`OpenChildren::add_before`] added ready for use.
    pub(crate) fn finish(&mut self) {
        self.children.reverse();
        self.add_up_runs_from(0);
    }

    /// Returns the number of rows below all the children.
    pub(crate) const fn row_count(&self) -> usize {
        self.row_count
    }

    /// Records that the child at `position` has `row_count` rows below it now.
    pub(crate) fn set_row_count(&mut self, position: usize, row_count: usize) {
        match self.children.binary_search_by_key(&position, |child| child.position) {
            Ok(index) => {
                let Some(child) = self.children.get_mut(index) else { return };
                let previous = child.row_count;
                child.row_count = row_count;
                self.row_count = self.row_count.saturating_sub(previous).saturating_add(row_count);
                let mut number = index.saturating_add(1);
                while let Some(end) = self.children.get_mut(number.saturating_sub(1)) {
                    end.run_row_count = end.run_row_count.saturating_sub(previous).saturating_add(row_count);
                    number = number.saturating_add(run_length(number));
                }
            }
            Err(_) if row_count == 0 => {}
            Err(index) => {
                self.children.insert(index, OpenChild { position, row_count, run_row_count: 0 });
                self.row_count = self.row_count.saturating_add(row_count);
                self.add_up_runs_from(index);
            }
        }
    }

    /// Returns the number of rows below the children before the one at `position`.
    pub(crate) fn rows_before(&self, position: usize) -> usize {
        let mut number = self.children.partition_point(|child| child.position < position);
        let mut row_count = 0_usize;
        while number > 0 {
            row_count = row_count.saturating_add(self.run_row_count(number));
            number = number.saturating_sub(run_length(number));
        }
        row_count
    }

    /// Returns where the row `row` is, counted from 0 at the node's first child: the position of the child that it shows or is below of, and how many rows
    /// after that child's own it is. The child can be one without rows below it.
    pub(crate) fn place_of(&self, row: usize) -> (usize, usize) {
        // The children before the last one whose own row is not after `row`, found by skipping runs half as long each time, and the rows below them.
        let mut skipped = 0_usize;
        let mut skipped_rows = 0_usize;
        let mut run = self.children.len().checked_ilog2().map_or(0, |digits| 1_usize << digits);
        while run > 0 {
            let end = skipped.saturating_add(run);
            let end_rows = skipped_rows.saturating_add(self.run_row_count(end));
            if self.children.get(end).is_some_and(|next| next.position.saturating_add(end_rows) <= row) {
                skipped = end;
                skipped_rows = end_rows;
            }
            run /= 2;
        }
        let Some(child) = self.children.get(skipped) else { return (row, 0) };
        let rows_after = row.checked_sub(child.position.saturating_add(skipped_rows));
        match rows_after {
            None => (row, 0),
            Some(rows_after) if rows_after <= child.row_count => (child.position, rows_after),
            Some(rows_after) => (child.position.saturating_add(rows_after.saturating_sub(child.row_count)), 0),
        }
    }

    /// Returns the number of rows below the children of the run that ends with child number `number`, counted from 1, or 0 when there is no such child.
    fn run_row_count(&self, number: usize) -> usize {
        number.checked_sub(1).and_then(|index| self.children.get(index)).map_or(0, |child| child.run_row_count)
    }

    /// Adds up the runs that end with the child at `index` or one after it, from the shorter runs that each is made of.
    fn add_up_runs_from(&mut self, index: usize) {
        for end in index..self.children.len() {
            let number = end.saturating_add(1);
            let start = number.saturating_sub(run_length(number));
            let mut row_count = self.children.get(end).map_or(0, |child| child.row_count);
            let mut part = end;
            while part > start {
                row_count = row_count.saturating_add(self.run_row_count(part));
                part = part.saturating_sub(run_length(part));
            }
            if let Some(child) = self.children.get_mut(end) {
                child.run_row_count = row_count;
            }
        }
    }
}

/// Returns how many children the run has that ends with child number `number`, counted from 1: the largest power of two that divides `number`.
const fn run_length(number: usize) -> usize {
    number.isolate_lowest_one()
}

#[cfg(test)]
#[path = "../tests/unit/open_children.rs"]
mod tests;
