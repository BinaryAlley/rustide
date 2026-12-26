//! The [`ComparisonOrder`] type.

use crate::ComparedSide;

/// An order in which the lines of two compared texts follow each other. The places in it are counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonOrder {
    /// The lines of one text alone.
    Lines(ComparedSide),
    /// The rows of both texts beside each other ([`crate::TextComparison::row`]).
    Rows,
    /// The rows of both texts joined to one ([`crate::TextComparison::joined_row`]).
    JoinedRows,
}
