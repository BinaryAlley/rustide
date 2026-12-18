//! The [`StatePart`] type.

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
}

impl Default for StatePart {
    fn default() -> Self {
        Self::new(None, None)
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_part.rs"]
mod tests;
