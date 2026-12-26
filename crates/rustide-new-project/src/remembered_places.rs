//! The [`RememberedPlaces`] type.

use std::path::Path;

use rustide_platform::is_same_path;
use rustide_workspace::ProjectChoicesFile;

use crate::wanted_creation::{SolutionPlace, WantedCreation};

/// How many locations the list on the second page of the dialog has at most.
const LOCATION_COUNT: usize = ProjectChoicesFile::CAPACITY;

/// Where a person's new solutions were created, which is where the next one begins (NEWPROJ-030).
#[derive(Debug, Clone, Default)]
pub(crate) struct RememberedPlaces {
    /// The locations, the last one first, each once.
    locations: Vec<String>,
    /// Whether the last solution and its project went into the same directory.
    is_same_directory: bool,
}

impl RememberedPlaces {
    /// Creates what is remembered from the `locations`, the last one first, and whether the last solution and its project went into the same directory.
    pub(crate) const fn new(locations: Vec<String>, is_same_directory: bool) -> Self {
        Self { locations, is_same_directory }
    }

    /// Returns the locations, the last one first.
    pub(crate) fn locations(&self) -> &[String] {
        &self.locations
    }

    /// Returns whether the last solution and its project went into the same directory.
    pub(crate) const fn is_same_directory(&self) -> bool {
        self.is_same_directory
    }

    /// Takes over the place of `wanted`, which a person has created. What went into a solution that was open does not count.
    pub(crate) fn note(&mut self, wanted: &WantedCreation) {
        let SolutionPlace::New { folder, .. } = &wanted.solution else { return };
        let Some(location) = folder.parent() else { return };
        self.locations.retain(|known| !is_same_path(Path::new(known), location));
        self.locations.insert(0, location.to_string_lossy().into_owned());
        self.locations.truncate(LOCATION_COUNT);
        self.is_same_directory = wanted.project_folder == *folder;
    }
}

#[cfg(test)]
#[path = "../tests/unit/remembered_places.rs"]
mod tests;
