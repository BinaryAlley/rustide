//! The [`StatePart`] type.

use serde_json::Value;

use crate::state_item::{cut_off, json_size_within};

/// The most bytes that the list of an answer takes as JSON (LONGSTATE-012): 4 MiB.
const MAXIMUM_LIST_SIZE: usize = 4 * 1024 * 1024;

/// Which part of a long state's list to read: where it starts and how many items it holds at most (specs/shell/reading-long-state.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatePart {
    /// The position of the first item, counted from 0. It can be past the end of the list.
    start: usize,
    /// The most items to return.
    count: usize,
}

impl StatePart {
    /// The most items a part holds when a read does not say how many (LONGSTATE-011).
    pub const DEFAULT_COUNT: usize = 200;
    /// The most items a part ever holds (LONGSTATE-012).
    pub const MAXIMUM_COUNT: usize = 1_000;

    /// Creates the part of up to `count` items from the one at `start` on. Without `start` it begins at the first item, without `count` it holds up to
    /// [`StatePart::DEFAULT_COUNT`] items, and it never holds more than [`StatePart::MAXIMUM_COUNT`].
    pub fn new(start: Option<usize>, count: Option<usize>) -> Self {
        Self { start: start.unwrap_or(0), count: count.unwrap_or(Self::DEFAULT_COUNT).min(Self::MAXIMUM_COUNT) }
    }

    /// Returns the position of the first item, counted from 0.
    pub const fn start(self) -> usize {
        self.start
    }

    /// Returns the most items to return.
    pub const fn count(self) -> usize {
        self.count
    }

    /// Returns the list for the answer from `items`, which are those of the whole list from [`Self::start`] on, each an object: as many as the part holds, or
    /// as many as fit into 4 MiB of JSON, but at least one. When not even the first fits, it is given with its long texts cut off and says so with `isCutOff`.
    ///
    /// Every long state makes its list with this, so that every answer can be sent (LONGSTATE-012). Give an iterator that makes each item when it is asked for
    /// it: once the list is full, no more are made.
    pub fn read_items(self, items: impl IntoIterator<Item = Value>) -> Vec<Value> {
        let mut list = Vec::new();
        // Each item takes the byte of its comma or, the last one, of the bracket behind it.
        let mut room = MAXIMUM_LIST_SIZE.saturating_sub(1);
        for item in items.into_iter().take(self.count) {
            if let Some(size) = json_size_within(&item, room.saturating_sub(1)) {
                room = room.saturating_sub(size).saturating_sub(1);
                list.push(item);
            } else {
                if list.is_empty() {
                    list.push(cut_off(item));
                }
                break;
            }
        }
        list
    }
}

impl Default for StatePart {
    fn default() -> Self {
        Self::new(None, None)
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_part.rs"]
mod tests;
