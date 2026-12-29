//! The [`PackageObstacle`] type.

/// Why a top-level package is no simple case, so that not everything can be done with it (NUGET-057). It is what the notes of the last restore show; the
/// frontend finds the rest in the text of the project file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageObstacle {
    /// The .NET SDK brings it (NUGET-036).
    FromSdk,
    /// Its version stands in a file for the whole solution.
    CentralVersions,
    /// The project asks for a range of versions or a floating one. It can be uninstalled, but not updated.
    VersionRange,
    /// Only some of the project's frameworks reference it.
    SomeFrameworks,
}

#[cfg(test)]
#[path = "../tests/unit/package_obstacle.rs"]
mod tests;
