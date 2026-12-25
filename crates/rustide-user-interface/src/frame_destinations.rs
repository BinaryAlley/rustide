//! The [`FrameDestinations`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::Task;
use rustide_platform::PathDestination;

/// Where the paths of the frames of one pause lead (DEBUGRUN-117). Nothing is taken over from one pause to the next, because the program can have turned a link
/// meanwhile.
#[derive(Debug, Default)]
pub(crate) struct FrameDestinations {
    /// The number of the pause; `None` before the first one whose frames were listed.
    pause: Option<u64>,
    /// Where the paths lead, once that was found out.
    found: HashMap<PathBuf, PathDestination>,
    /// Finds it out. It is given up with the pause.
    _following: Option<Task<()>>,
}

impl FrameDestinations {
    /// Creates what is known of the pause `pause` while `following` still finds out where the paths lead, which it tells with [`Self::take`].
    pub(crate) fn following(pause: u64, following: Task<()>) -> Self {
        Self { pause: Some(pause), found: HashMap::new(), _following: Some(following) }
    }

    /// Returns whether these are the paths of the pause `pause`.
    pub(crate) fn is_of(&self, pause: u64) -> bool {
        self.pause == Some(pause)
    }

    /// Takes `found`, where the paths of the pause `pause` lead, unless another pause has come since.
    pub(crate) fn take(&mut self, pause: u64, found: HashMap<PathBuf, PathDestination>) {
        if self.is_of(pause) {
            self.found = found;
        }
    }

    /// Returns where `path` led in the pause `pause`; `None` when that is not known, or not yet.
    pub(crate) fn of(&self, pause: u64, path: &Path) -> Option<&PathDestination> {
        self.found.get(path).filter(|_| self.is_of(pause))
    }
}

#[cfg(test)]
#[path = "../tests/unit/frame_destinations.rs"]
mod tests;
