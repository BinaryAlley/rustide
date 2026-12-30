//! The [`AllocationTree`] and [`AllocationTreeRow`] types.

use std::{cmp::Reverse, collections::HashMap, ops::Range};

use crate::{
    AllocationCaller, AllocationEstimate, HeapSnapshotError,
    allocation_record::NO_PARENT,
    memory_room::{collected, push_into, refused, room_for},
    numbers::{to_number, to_place},
};

/// How many rows a tree can have. The callers of very different deep calls could otherwise need any amount of memory.
const MAXIMUM_ROWS: usize = 4_000_000;

/// What the rows of a tree of calls from above begin with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TreeKind {
    /// The threads.
    Threads,
    /// The first methods of all threads together.
    Merged,
}

/// A row of an [`AllocationTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationTreeRow {
    /// Who has called.
    pub caller: AllocationCaller,
    /// The number of its [`Place`](crate::AllocationSubject::Place), in a tree that begins with the threads.
    pub place: Option<u32>,
    /// Which rows are directly below it, the largest first.
    pub children: Range<usize>,
    /// How much was allocated there and in all rows that it leads to.
    pub total: AllocationEstimate,
    /// How much the method itself has allocated there.
    pub own: AllocationEstimate,
}

/// Calls as a tree, in which the rows with the same parent are next to each other (MEMPROF-092).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllocationTree {
    /// The rows.
    rows: Vec<AllocationTreeRow>,
    /// How many of them, from the first one on, have no parent.
    root_count: usize,
    /// Whether rows were left out because there were too many.
    is_cut: bool,
}

impl AllocationTree {
    /// Returns all rows. A row is always behind its parent.
    pub fn rows(&self) -> &[AllocationTreeRow] {
        &self.rows
    }

    /// Returns which rows have no parent.
    pub const fn roots(&self) -> Range<usize> {
        0..self.root_count
    }

    /// Returns whether rows were left out because there were too many. The numbers of the others are right.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }
}

/// A row while its tree is put together.
#[derive(Debug, Clone, Copy)]
struct UnsortedRow {
    /// The number of the row above it, which is lower, or [`NO_PARENT`].
    parent: u32,
    /// Who has called.
    caller: AllocationCaller,
    /// The number of its place.
    place: Option<u32>,
    /// How much was allocated there and in all rows that it leads to.
    total: AllocationEstimate,
    /// How much was allocated there.
    own: AllocationEstimate,
}

/// Puts a tree together.
#[derive(Debug, Default)]
pub(crate) struct TreeBuilder {
    /// The rows in the order in which they were added.
    rows: Vec<UnsortedRow>,
    /// The number of each row by the one above it and who has called.
    numbers: HashMap<(u32, AllocationCaller), u32>,
    /// Whether there was no room for a row.
    is_cut: bool,
}

impl TreeBuilder {
    /// Returns the number of the row of `caller` below `parent`, which is added with `place` when it is not there. Returns `None` when there are too many.
    pub(crate) fn row(&mut self, parent: u32, caller: AllocationCaller, place: Option<u32>) -> Result<Option<u32>, HeapSnapshotError> {
        if let Some(number) = self.numbers.get(&(parent, caller)) {
            return Ok(Some(*number));
        }
        if self.rows.len() >= MAXIMUM_ROWS {
            self.is_cut = true;
            return Ok(None);
        }
        let number = to_number(self.rows.len());
        self.numbers.try_reserve(1).map_err(|_| refused::<(u32, AllocationCaller, u32)>(self.rows.len()))?;
        push_into(&mut self.rows, UnsortedRow { parent, caller, place, total: AllocationEstimate::default(), own: AllocationEstimate::default() })?;
        self.numbers.insert((parent, caller), number);
        Ok(Some(number))
    }

    /// Adds `estimate` to what the row `number` has together, and also to its own if `is_own` holds.
    pub(crate) fn add(&mut self, number: u32, estimate: AllocationEstimate, is_own: bool) {
        if let Some(row) = self.rows.get_mut(to_place(number)) {
            row.total += estimate;
            if is_own {
                row.own += estimate;
            }
        }
    }

    /// Adds `estimate` to what the row `number` has itself.
    pub(crate) fn add_own(&mut self, number: u32, estimate: AllocationEstimate) {
        if let Some(row) = self.rows.get_mut(to_place(number)) {
            row.own += estimate;
        }
    }

    /// Returns the tree, with the largest row first among those with the same parent.
    pub(crate) fn finish(self) -> Result<AllocationTree, HeapSnapshotError> {
        let count = self.rows.len();
        let mut order: Vec<u32> = collected(0..to_number(count), count)?;
        let key = |number: &u32| {
            let row = self.rows.get(to_place(*number));
            row.map_or((NO_PARENT, Reverse(0), AllocationCaller::Method(0)), |row| (row.parent, Reverse(row.total.bytes), row.caller))
        };
        order.sort_unstable_by_key(key);
        let parent = |place: usize| order.get(place).and_then(|number| self.rows.get(to_place(*number))).map_or(NO_PARENT, |row| row.parent);
        // Those without a parent are the last ones in that order.
        let first_root = order.partition_point(|number| key(number).0 != NO_PARENT);
        let mut rows: Vec<AllocationTreeRow> = room_for(count)?;
        let mut waiting: Vec<u32> = room_for(count)?;
        waiting.extend(order.iter().skip(first_root));
        let root_count = waiting.len();
        let mut next = 0;
        while let Some((number, row)) = waiting.get(next).copied().and_then(|number| Some((number, self.rows.get(to_place(number))?))) {
            let first = order.partition_point(|other| key(other).0 < number);
            let start = waiting.len();
            waiting.extend((first..first_root).take_while(|place| parent(*place) == number).filter_map(|place| order.get(place)));
            rows.push(AllocationTreeRow { caller: row.caller, place: row.place, children: start..waiting.len(), total: row.total, own: row.own });
            next += 1;
        }
        Ok(AllocationTree { rows, root_count, is_cut: self.is_cut })
    }
}
