//! The [`RememberedCreations`] and [`NotedCreation`] types.

use rustide_workspace::{ProjectChoices, UsedProjectKind};

use crate::{kind_name::KindName, remembered_kinds::RememberedKinds, remembered_places::RememberedPlaces, wanted_creation::WantedCreation};

/// What the projects that a person has created leave for the next dialog, also after Rustide was started again (NEWPROJ-030, NEWPROJ-112, NEWPROJ-113).
#[derive(Debug, Clone, Default)]
pub(crate) struct RememberedCreations {
    /// Where the new solutions were created.
    pub places: RememberedPlaces,
    /// The kinds.
    pub kinds: RememberedKinds,
}

impl RememberedCreations {
    /// Creates what is remembered from the `choices` in the file.
    pub(crate) fn of(choices: ProjectChoices) -> Self {
        let kinds = choices.kinds.into_iter().map(|used| KindName { kind: used.kind, language: used.language, group: used.group }).collect();
        Self { places: RememberedPlaces::new(choices.locations, choices.is_same_directory), kinds: RememberedKinds::new(kinds) }
    }

    /// Takes over `creation`.
    pub(crate) fn note(&mut self, creation: &NotedCreation) {
        self.places.note(&creation.wanted);
        self.kinds.note(&creation.kind);
    }

    /// Returns what is remembered as the file keeps it.
    pub(crate) fn to_choices(&self) -> ProjectChoices {
        let used = |name: &KindName| UsedProjectKind { kind: name.kind.clone(), language: name.language.clone(), group: name.group.clone() };
        let kinds = self.kinds.names().iter().map(used).collect();
        ProjectChoices { locations: self.places.locations().to_vec(), is_same_directory: self.places.is_same_directory(), kinds }
    }
}

/// A project that a person has created.
#[derive(Debug, Clone)]
pub(crate) struct NotedCreation {
    /// What was to be created.
    pub wanted: WantedCreation,
    /// The kind, as the .NET SDK calls it.
    pub kind: KindName,
}
