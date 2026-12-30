//! The [`NodeKind`] type.

use crate::{FileKind, ProjectKind};

/// What a node of the solution tree stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// The solution itself, the root.
    Solution,
    /// A solution folder.
    SolutionFolder,
    /// A project whose evaluation has not finished yet, or has succeeded.
    Project(ProjectKind),
    /// A project that could not be loaded.
    FailedProject,
    /// A project that the user has unloaded (SECTX-056).
    UnloadedProject,
    /// The one row below a project that is not loaded. It repeats the project's text, or says that the user has unloaded it, and stands for nothing on the
    /// disk (SETREE-042).
    UnloadedProjectText,
    /// The Dependencies node of an SDK-style project.
    Dependencies,
    /// A group under Dependencies.
    DependencyGroup(DependencyGroupKind),
    /// One dependency inside a group.
    Dependency(DependencyGroupKind),
    /// The project's properties folder, usually `Properties`.
    PropertiesFolder,
    /// The web root folder of a web project, `wwwroot`.
    WebRootFolder,
    /// A folder inside a project.
    Folder,
    /// A file, in a project or a solution folder.
    File(FileKind),
}

/// The groups under a project's Dependencies node, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DependencyGroupKind {
    /// Analyzer assemblies.
    Analyzers,
    /// Shared frameworks.
    Frameworks,
    /// NuGet packages.
    Packages,
    /// Referenced projects.
    Projects,
}

impl DependencyGroupKind {
    /// Returns the group's label in the tree.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Analyzers => "Analyzers",
            Self::Frameworks => "Frameworks",
            Self::Packages => "Packages",
            Self::Projects => "Projects",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/node_kind.rs"]
mod tests;
