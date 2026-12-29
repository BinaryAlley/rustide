//! The [`PackageRow`] type.

/// A row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageRow {
    /// The heading of a group, with the number of its packages that fit the search.
    Group(PackageGroup, usize),
    /// The result of the search at this place.
    Found(usize),
    /// The installed package at this place, on Installed and on Updates.
    Installed(usize),
}

/// A group on the page Installed (NUGET-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageGroup {
    /// The packages that the project file names.
    TopLevel,
    /// Those that come with others.
    Transitive,
}

impl PackageGroup {
    /// Returns the group that commands call `name`, or `None` when none is called so.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::TopLevel, Self::Transitive].into_iter().find(|group| group.name() == name)
    }

    /// Returns what commands and the state call the group.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::TopLevel => "top-level",
            Self::Transitive => "transitive",
        }
    }
}
