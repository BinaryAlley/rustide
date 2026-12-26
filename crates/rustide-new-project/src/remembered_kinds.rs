//! The [`RememberedKinds`] type.

use rustide_workspace::ProjectChoicesFile;

use crate::kind_name::KindName;

/// How many kinds the list beside the kinds has at most.
const KIND_COUNT: usize = ProjectChoicesFile::CAPACITY;

/// The kinds that a person has created projects of (NEWPROJ-018, NEWPROJ-112).
#[derive(Debug, Clone, Default)]
pub(crate) struct RememberedKinds {
    /// The kinds, the one used last first, each once.
    names: Vec<KindName>,
}

impl RememberedKinds {
    /// Creates what is remembered from the `names` of the kinds, the one used last first.
    pub(crate) const fn new(names: Vec<KindName>) -> Self {
        Self { names }
    }

    /// Returns the kinds, the one used last first.
    pub(crate) fn names(&self) -> &[KindName] {
        &self.names
    }

    /// Takes over that a person has created a project of the kind called `name`.
    pub(crate) fn note(&mut self, name: &KindName) {
        self.names.retain(|known| !known.is_same_kind(name));
        self.names.insert(0, name.clone());
        self.names.truncate(KIND_COUNT);
    }
}

#[cfg(test)]
#[path = "../tests/unit/remembered_kinds.rs"]
mod tests;
