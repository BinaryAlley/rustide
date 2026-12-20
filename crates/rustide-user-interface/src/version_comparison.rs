//! The [`VersionComparison`] type.

use std::path::PathBuf;

use crate::{ComparedVersion, open_comparison::ComparisonSide};

/// Two versions of one file, between which a question lets the user choose ([`crate::PreparedQuestion::with_comparison`]). The shell compares them line by line
/// in the background, and shows them beside each other in place of the list of items.
#[derive(Debug, Clone)]
pub struct VersionComparison {
    /// The file. An agent sees the texts only when it may read that.
    pub path: PathBuf,
    /// Which of several files it is that wait for a decision, counted from 1.
    pub number: usize,
    /// How many there are. One alone is not numbered.
    pub count: usize,
    /// The version on the left.
    pub left: ComparedVersion,
    /// The version on the right.
    pub right: ComparedVersion,
}

impl VersionComparison {
    /// Returns the version on `side`.
    pub(crate) const fn version(&self, side: ComparisonSide) -> &ComparedVersion {
        match side {
            ComparisonSide::Left => &self.left,
            ComparisonSide::Right => &self.right,
        }
    }
}
