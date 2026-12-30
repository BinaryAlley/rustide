//! The icon of each kind of node (SETREE-016 to SETREE-025 and the Icons table of `specs/solution-explorer/tree.md`).

use rustide_user_interface::{FAILED_PROJECT_ICON, UNLOADED_PROJECT_ICON, project_icon};
use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind};

/// The name of the arrow that lies over the icon of a linked file (SETREE-043).
pub(crate) const LINKED_FILE_ARROW: &str = "linked-file-arrow";

/// Returns the name of the icon of a file or folder that its project does not include, whatever its type (SETOOL-024). `kind` says which of the two it is.
pub(crate) const fn excluded_icon(kind: NodeKind) -> &'static str {
    if matches!(kind, NodeKind::File(_)) { "excluded-file" } else { "excluded-folder" }
}

/// Returns the name of the icon a node of `kind` shows, or `None` for the row below a project that is not loaded, which has none (SETREE-042).
pub(crate) const fn node_icon(kind: NodeKind) -> Option<&'static str> {
    Some(match kind {
        NodeKind::UnloadedProjectText => return None,
        NodeKind::FailedProject => FAILED_PROJECT_ICON,
        NodeKind::UnloadedProject => UNLOADED_PROJECT_ICON,
        NodeKind::Solution => "solution",
        NodeKind::SolutionFolder | NodeKind::Folder => "folder-closed",
        NodeKind::Project(kind) => project_icon(kind),
        NodeKind::Dependencies => "dependencies",
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers) | NodeKind::Dependency(DependencyGroupKind::Analyzers) => "analyzers",
        NodeKind::DependencyGroup(DependencyGroupKind::Frameworks) | NodeKind::Dependency(DependencyGroupKind::Frameworks) => "frameworks",
        NodeKind::DependencyGroup(DependencyGroupKind::Packages) => "packages-group",
        NodeKind::Dependency(DependencyGroupKind::Packages) => "packages",
        NodeKind::DependencyGroup(DependencyGroupKind::Projects) | NodeKind::Dependency(DependencyGroupKind::Projects) => "project-reference",
        NodeKind::PropertiesFolder => "properties-folder",
        NodeKind::WebRootFolder => "web-root-folder",
        NodeKind::File(FileKind::CSharp) => "csharp-file",
        NodeKind::File(FileKind::Json) => "json-file",
        NodeKind::File(FileKind::Yaml) => "yaml-file",
        NodeKind::File(FileKind::Image) => "image-file",
        NodeKind::File(FileKind::Markdown) => "markdown-file",
        NodeKind::File(FileKind::Http) => "http-file",
        NodeKind::File(FileKind::Xml | FileKind::Razor | FileKind::Web | FileKind::Other) => "file",
    })
}

#[cfg(test)]
#[path = "../tests/unit/node_icon.rs"]
mod tests;
