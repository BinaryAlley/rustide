//! The [`RowHighlight`] type.

/// Which row of an open list is highlighted, by the pointer or by the arrow keys, whichever came last (NAVHIST-013, QUICKFIND-056). The keys go on from the
/// row under the pointer.
///
/// The list draws the row under the pointer itself while [`Self::follows_pointer`] says so, as a hover, so that this does not outlast the pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RowHighlight {
    /// The row that the keys went to last, unless the pointer came to a row since.
    by_keys: Option<usize>,
    /// The row under the pointer, or the one that the list begins at until the pointer comes to a row. It is not drawn for that.
    under_pointer: Option<usize>,
}

impl RowHighlight {
    /// Creates the highlight of a list that has just opened. The keys go on from `row`, such as the present choice, and Enter takes it, but it does not look
    /// highlighted yet.
    pub const fn starting_at(row: Option<usize>) -> Self {
        Self { by_keys: None, under_pointer: row }
    }

    /// Creates the highlight of a list in which `row` is marked, as if the keys had gone there, or no row.
    pub const fn marking(row: Option<usize>) -> Self {
        Self { by_keys: row, under_pointer: None }
    }

    /// Returns the highlighted row, which Enter takes.
    pub fn row(&self) -> Option<usize> {
        self.by_keys.or(self.under_pointer)
    }

    /// Returns whether the highlight at `row` is that of the keys, which the list has to draw.
    pub fn is_of_keys(&self, row: usize) -> bool {
        self.by_keys == Some(row)
    }

    /// Returns whether the row under the pointer is the highlighted one.
    pub const fn follows_pointer(&self) -> bool {
        self.by_keys.is_none()
    }

    /// Takes note that the pointer came to `row`, or left it when not `is_inside`.
    pub fn point_to(&mut self, row: usize, is_inside: bool) {
        if is_inside {
            *self = Self { by_keys: None, under_pointer: Some(row) };
        } else if self.under_pointer == Some(row) {
            self.under_pointer = None;
        }
    }

    /// Goes to the next row below for the key "down", or above for "up", among the first `row_count` ones that `can_be_highlighted`, and stays where it is when
    /// there is none. Without a highlighted row it begins at that end of the list. It returns whether `key` is one of the two.
    pub fn press(&mut self, key: &str, row_count: usize, can_be_highlighted: impl Fn(usize) -> bool) -> bool {
        let mut rows = 0..row_count;
        let next = match (key, self.row()) {
            ("down", current) => rows.find(|row| current.is_none_or(|from| *row > from) && can_be_highlighted(*row)),
            ("up", current) => rows.rfind(|row| current.is_none_or(|from| *row < from) && can_be_highlighted(*row)),
            _ => return false,
        };
        if next.is_some() {
            self.by_keys = next;
        }
        true
    }
}

#[cfg(test)]
#[path = "../tests/unit/row_highlight.rs"]
mod tests;
