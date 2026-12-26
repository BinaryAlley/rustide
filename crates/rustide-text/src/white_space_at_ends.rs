//! The [`WhiteSpaceAtEnds`] type.

use std::ops::Range;

/// What the spaces and tabs at the start and at the end of a line mean when two texts are compared. Those inside a line always count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhiteSpaceAtEnds {
    /// They make a difference like any other character.
    Counted,
    /// Lines that differ only in them are equal.
    Ignored,
}

impl WhiteSpaceAtEnds {
    /// Returns the bytes of `line` that are compared.
    pub(crate) fn compared_part(self, line: &str) -> Range<usize> {
        match self {
            Self::Counted => 0..line.len(),
            Self::Ignored => {
                let start = line.len() - line.trim_start_matches([' ', '\t']).len();
                start..line.trim_end_matches([' ', '\t']).len().max(start)
            }
        }
    }
}
