//! The [`SaveRecovery`] type.

use crate::TwoVersions;

/// What became of a save that was cut off (FILECMD-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRecovery {
    /// The file holds the new text now, and nothing is left of the save.
    Finished,
    /// The save was not cut off: somebody is just saving the file, maybe another Rustide. Everything stays as it is.
    StillRunning,
    /// The new text was not written to its end, or is damaged. Everything stays as it is.
    Incomplete,
    /// Something else has changed the file since, so the user has to choose one of the two versions. Both stay as they are.
    Changed(TwoVersions),
    /// There is nothing to finish any more, because somebody has done it, such as another Rustide.
    Gone,
    /// The save cannot be finished now, for example because the file is protected against writing. Both files stay as they are.
    Failed {
        /// Why not.
        reason: String,
    },
}
