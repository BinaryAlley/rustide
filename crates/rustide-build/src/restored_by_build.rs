//! The [`RestoredByBuild`] type.

/// The projects whose packages a build restores before it builds (BUILD-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RestoredByBuild {
    /// None: it uses the packages that are there.
    #[default]
    Nothing,
    /// Those of the projects that it was asked for and of what they need. What other projects lack stays missing (BUILD-015).
    ChosenProjects,
    /// Those of the whole solution.
    Solution,
}
