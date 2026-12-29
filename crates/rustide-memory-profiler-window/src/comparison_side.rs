//! The [`ComparisonSide`] type, and what commands call the objects that a comparison tells apart.

use rustide_heap_snapshot::ObjectChange;

/// What has become of objects between two snapshots, each with what commands call it (MEMPROF-043).
pub(crate) const CHANGES: [(&str, ObjectChange); 3] = [("surviving", ObjectChange::Surviving), ("new", ObjectChange::New), ("dead", ObjectChange::Dead)];

/// Returns what commands call `change`.
pub(crate) const fn change_name(change: ObjectChange) -> &'static str {
    match change {
        ObjectChange::Surviving => "surviving",
        ObjectChange::New => "new",
        ObjectChange::Dead => "dead",
    }
}

/// Returns what a person calls the objects of `change`.
pub(crate) const fn change_label(change: ObjectChange) -> &'static str {
    match change {
        ObjectChange::Surviving => "Surviving Objects",
        ObjectChange::New => "New Objects",
        ObjectChange::Dead => "Dead Objects",
    }
}

/// One of the two snapshots of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComparisonSide {
    /// The older one.
    Before,
    /// The newer one.
    After,
}

impl ComparisonSide {
    /// Returns the only snapshot that has the objects of `change`, or `None` when both have them.
    pub(crate) const fn only_one_with(change: ObjectChange) -> Option<Self> {
        match change {
            ObjectChange::Surviving => None,
            ObjectChange::New => Some(Self::After),
            ObjectChange::Dead => Some(Self::Before),
        }
    }

    /// Returns what commands call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }

    /// Returns the side that commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Before, Self::After].into_iter().find(|side| side.name() == name)
    }
}
