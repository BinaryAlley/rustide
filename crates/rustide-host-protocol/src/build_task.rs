//! The [`BuildTask`] type.

/// What a [`crate::BuildSolutionRequest`] asks to be done with the projects it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildTask {
    /// They are built where they are out of date (BUILD-011).
    #[default]
    Build,
    /// What earlier builds produced for them is deleted, and then they are built (BUILD-013).
    Rebuild,
    /// What earlier builds produced for them is deleted, and nothing is built (BUILD-014). Packages are not restored for it.
    Clean,
    /// They are built where they are out of date, and then a NuGet package is made of each (BUILD-019).
    Pack,
}

#[cfg(test)]
#[path = "../tests/unit/build_task.rs"]
mod tests;
