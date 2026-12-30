//! The [`PackagePage`] and [`DetailsPage`] types.

/// A page of a NuGet window (NUGET-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackagePage {
    /// Finds packages at the sources.
    Browse,
    /// The packages that the project has.
    Installed,
    /// The top-level packages with a newer version.
    Updates,
    /// The packages of which the projects of the solution use different versions. Only the window of the solution has it (NUGET-095).
    Consolidate,
}

impl PackagePage {
    /// Returns the page that commands call `name`, or `None` when none is called so.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Browse, Self::Installed, Self::Updates, Self::Consolidate].into_iter().find(|page| page.name() == name)
    }

    /// Returns what commands and the state call the page.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Browse => "browse",
            Self::Installed => "installed",
            Self::Updates => "updates",
            Self::Consolidate => "consolidate",
        }
    }

    /// Returns whether everything that the page lists is known without the sources, so that every agent may read it (NUGET-072).
    pub(crate) const fn is_local(self) -> bool {
        match self {
            Self::Installed | Self::Consolidate => true,
            Self::Browse | Self::Updates => false,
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
