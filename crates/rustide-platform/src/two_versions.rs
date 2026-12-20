//! The [`TwoVersions`] type.

use std::path::Path;

use crate::{FileVersion, SavedVersion, UnfinishedSave};

/// The two versions of a file whose save was cut off and which something else has changed since: the file as it is, and the text that was being saved. Both
/// stay on the disk until the user has chosen one (FILECMD-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwoVersions {
    /// The save.
    save: UnfinishedSave,
    /// The file as it is.
    current: FileVersion,
    /// The text that was being saved.
    new: FileVersion,
}

impl TwoVersions {
    /// Creates the choice between `current` and `new` for the file of `save`.
    pub(crate) const fn new(save: UnfinishedSave, current: FileVersion, new: FileVersion) -> Self {
        Self { save, current, new }
    }

    /// Returns the file.
    pub fn target(&self) -> &Path {
        self.save.target()
    }

    /// Returns one of the versions.
    pub const fn version(&self, version: SavedVersion) -> &FileVersion {
        match version {
            SavedVersion::Current => &self.current,
            SavedVersion::New => &self.new,
        }
    }
}
