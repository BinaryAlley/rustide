//! Unit tests for the icon of each kind of node.

use std::path::Path;

use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::node_icon::node_icon;

/// Every kind of node.
fn every_kind() -> Vec<NodeKind> {
    let groups = [DependencyGroupKind::Analyzers, DependencyGroupKind::Frameworks, DependencyGroupKind::Packages, DependencyGroupKind::Projects];
    let files = [
        FileKind::CSharp,
        FileKind::Json,
        FileKind::Xml,
        FileKind::Yaml,
        FileKind::Image,
        FileKind::Razor,
        FileKind::Web,
        FileKind::Markdown,
        FileKind::Http,
        FileKind::Other,
    ];
    let projects = [ProjectKind::CSharp, ProjectKind::Web, ProjectKind::Test, ProjectKind::Other];
    let mut kinds = vec![
        NodeKind::Solution,
        NodeKind::SolutionFolder,
        NodeKind::FailedProject,
        NodeKind::Dependencies,
        NodeKind::PropertiesFolder,
        NodeKind::WebRootFolder,
        NodeKind::Folder,
    ];
    kinds.extend(projects.map(NodeKind::Project));
    kinds.extend(groups.map(NodeKind::DependencyGroup));
    kinds.extend(groups.map(NodeKind::Dependency));
    kinds.extend(files.map(NodeKind::File));
    kinds
}

#[test]
fn node_icon_when_called_for_any_kind_should_name_an_icon_we_drew() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    for kind in every_kind() {
        // Act
        let name = node_icon(kind);

        // Assert
        assert!(sources.join(format!("{name}.pcraft")).is_file(), "case: {kind:?}, icon: {name}");
    }
}

#[test]
fn node_icon_when_kinds_differ_in_meaning_should_tell_them_apart() {
    // Arrange
    let pairs = [
        (NodeKind::Project(ProjectKind::CSharp), NodeKind::Project(ProjectKind::Web)),
        (NodeKind::Project(ProjectKind::Web), NodeKind::Project(ProjectKind::Test)),
        (NodeKind::Folder, NodeKind::PropertiesFolder),
        (NodeKind::PropertiesFolder, NodeKind::WebRootFolder),
        (NodeKind::File(FileKind::CSharp), NodeKind::File(FileKind::Json)),
    ];

    for (first, second) in pairs {
        // Act
        let icons = (node_icon(first), node_icon(second));

        // Assert
        assert_ne!(icons.0, icons.1, "case: {first:?} and {second:?}");
    }
}
