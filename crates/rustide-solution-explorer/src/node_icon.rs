//! The icon of each kind of node (SETREE-016 to SETREE-025 and the Icons table of `specs/solution-explorer/tree.md`).

use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

/// Returns the name of the icon a node of `kind` shows.
pub(crate) const fn node_icon(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Solution => "solution",
        NodeKind::SolutionFolder | NodeKind::Folder => "folder-closed",
        NodeKind::Project(ProjectKind::CSharp) => "csharp-project",
        NodeKind::Project(ProjectKind::Web) => "web-project",
        NodeKind::Project(ProjectKind::Test) => "test-project",
        NodeKind::Dependencies => "dependencies",
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers) | NodeKind::Dependency(DependencyGroupKind::Analyzers) => "analyzers",
        NodeKind::DependencyGroup(DependencyGroupKind::Frameworks) | NodeKind::Dependency(DependencyGroupKind::Frameworks) => "frameworks",
        NodeKind::DependencyGroup(DependencyGroupKind::Packages) => "packages-group",
        NodeKind::Dependency(DependencyGroupKind::Packages) => "packages",
        NodeKind::Project(ProjectKind::Other)
        | NodeKind::FailedProject
        | NodeKind::DependencyGroup(DependencyGroupKind::Projects)
        | NodeKind::Dependency(DependencyGroupKind::Projects) => "project-reference",
        NodeKind::PropertiesFolder => "properties-folder",
        NodeKind::WebRootFolder => "web-root-folder",
        NodeKind::File(FileKind::CSharp) => "csharp-file",
        NodeKind::File(FileKind::Json) => "json-file",
        NodeKind::File(FileKind::Yaml) => "yaml-file",
        NodeKind::File(FileKind::Image) => "image-file",
        NodeKind::File(FileKind::Xml | FileKind::Razor | FileKind::Web | FileKind::Markdown | FileKind::Http | FileKind::Other) => "file",
    }
}

#[cfg(test)]
#[path = "../tests/unit/node_icon.rs"]
mod tests;
