//! The [`ChoiceOutcome`] type.

use std::path::PathBuf;

/// What came of the user's choice between two versions of a file ([`crate::TwoVersions::choose`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceOutcome {
    /// The chosen version is the file, and the other one was discarded.
    Discarded,
    /// The chosen version is the file, and the other one is still on the disk, because it could not be discarded. Nobody is asked about it again.
    Kept {
        /// Where the other version is.
        path: PathBuf,
    },
    /// Nothing was done, because one of the versions is not the one any more that the user has seen.
    Outdated,
}
