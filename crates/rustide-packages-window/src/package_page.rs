//! The [`PackagePage`] and [`DetailsPage`] types.

/// A page of the NuGet window of a project (NUGET-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackagePage {
    /// Finds packages at the sources.
    Browse,
    /// The packages that the project has.
    Installed,
    /// The top-level packages with a newer version.
    Updates,
}

impl PackagePage {
    /// Returns the page that commands call `name`, or `None` when none is called so.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Browse, Self::Installed, Self::Updates].into_iter().find(|page| page.name() == name)
    }

    /// Returns what commands and the state call the page.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Browse => "browse",
            Self::Installed => "installed",
            Self::Updates => "updates",
        }
    }
}

/// What stands below the versions of the selected package (NUGET-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailsPage {
    /// The package's own text.
    Readme,
    /// What is known about it.
    Details,
    /// The text of its license, if the package brings one.
    License,
}

impl DetailsPage {
    /// Returns the page that commands call `name`, or `None` when none is called so.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Readme, Self::Details, Self::License].into_iter().find(|page| page.name() == name)
    }

    /// Returns what commands and the state call the page.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Readme => "readme",
            Self::Details => "details",
            Self::License => "license",
        }
    }
}
