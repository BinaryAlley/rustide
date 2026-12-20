//! The [`ColumnSorting`], [`SortDirection`] and [`SortValue`] types: sorting the items of a list by a column.

use std::cmp::Ordering;

/// The column that a [`crate::ColumnList`] is sorted by, and how. The owner of the list sorts its rows itself, because only it knows which of them stand for
/// others, and tells the list what to show in its headings ([`crate::ColumnList::set_sorting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSorting {
    /// The id of the column.
    pub column: &'static str,
    /// Which end comes first.
    pub direction: SortDirection,
}

/// Which end of the values comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    /// The beginning of the alphabet, or the smallest number.
    Up,
    /// The end of the alphabet, or the greatest number.
    Down,
}

/// What an item has in the column that the items are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortValue<'item> {
    /// A text. Capitals do not matter.
    Text(&'item str),
    /// A number.
    Number(u64),
}

impl ColumnSorting {
    /// Returns the sorting after a click on the heading of `column` while the list is sorted by `current`: upwards at first, then downwards, and then not at
    /// all.
    pub fn after_click(current: Option<Self>, column: &'static str) -> Option<Self> {
        match current.filter(|sorting| sorting.column == column).map(|sorting| sorting.direction) {
            None => Some(Self { column, direction: SortDirection::Up }),
            Some(SortDirection::Up) => Some(Self { column, direction: SortDirection::Down }),
            Some(SortDirection::Down) => None,
        }
    }
}

impl SortDirection {
    /// Returns the direction that commands and states call `name`, if there is one.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Up, Self::Down].into_iter().find(|direction| direction.name() == name)
    }

    /// Returns what commands and states call the direction.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    /// Sorts `items` by what `value` returns for each of them. Equal ones keep their order in both directions. With many items it takes long, so call it off
    /// the user interface thread for them.
    pub fn sort_by_key<'item, T>(self, items: &mut [T], value: impl Fn(&T) -> SortValue<'item>) {
        items.sort_by(|one, other| {
            let (one, other) = (value(one), value(other));
            match self {
                Self::Up => one.compare(other),
                Self::Down => other.compare(one),
            }
        });
    }
}

impl SortValue<'_> {
    /// Returns which of the two comes first in the direction [`SortDirection::Up`]. Numbers come before texts.
    fn compare(self, other: SortValue<'_>) -> Ordering {
        match (self, other) {
            (Self::Text(one), SortValue::Text(other)) => compare_texts(one, other),
            (Self::Number(one), SortValue::Number(other)) => one.cmp(&other),
            (Self::Number(_), SortValue::Text(_)) => Ordering::Less,
            (Self::Text(_), SortValue::Number(_)) => Ordering::Greater,
        }
    }
}

/// Compares two texts letter by letter without regard to capitals, in any alphabet.
fn compare_texts(one: &str, other: &str) -> Ordering {
    if one.is_ascii() && other.is_ascii() {
        return one.bytes().map(|byte| byte.to_ascii_lowercase()).cmp(other.bytes().map(|byte| byte.to_ascii_lowercase()));
    }
    one.chars().flat_map(char::to_lowercase).cmp(other.chars().flat_map(char::to_lowercase))
}
