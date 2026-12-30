//! The [`PackageObstacle`] type.

/// Why a top-level package is no simple case, so that nothing can be done with it (NUGET-057). It is what the notes of the last restore show; the
/// frontend finds the rest in the text of the project file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageObstacle {
    /// The .NET SDK brings it (NUGET-036).
    FromSdk,
    /// Only some of the project's frameworks reference it.
    SomeFrameworks,
}

#[cfg(test)]
#[path = "../tests/unit/package_obstacle.rs"]
mod tests;
