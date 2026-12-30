//! Unit tests for the icon of each kind of node.

use std::path::Path;

use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::node_icon::{LINKED_FILE_ARROW, excluded_icon, node_icon};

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
    let projects = [ProjectKind::CSharp, ProjectKind::Web, ProjectKind::Test, ProjectKind::Container, ProjectKind::Other];
    let mut kinds = vec![
        NodeKind::Solution,
        NodeKind::SolutionFolder,
        NodeKind::FailedProject,
        NodeKind::UnloadedProject,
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
        let name = node_icon(kind).unwrap_or_default();

        // Assert
        assert!(sources.join(format!("{name}.pcraft")).is_file(), "case: {kind:?}, icon: {name}");
    }
}

/// Covers SETREE-021: Markdown and HTTP request files have icons of their own, not the plain page.
#[test]
fn node_icon_when_given_a_markdown_and_an_http_file_should_name_an_icon_of_its_own_for_each() {
    // Act
    let names = [FileKind::Markdown, FileKind::Http, FileKind::Other].map(|kind| node_icon(NodeKind::File(kind)));

    // Assert
    assert_eq!(names, [Some("markdown-file"), Some("http-file"), Some("file")]);
}

/// Covers SETOOL-024: a folder and a file have an icon of their own that we drew, and a file has the same whatever its type.
#[test]
fn excluded_icon_when_called_for_a_folder_and_files_should_name_two_icons_we_drew() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let kinds = [NodeKind::Folder, NodeKind::File(FileKind::CSharp), NodeKind::File(FileKind::Other)];

    // Act
    let names = kinds.map(excluded_icon);

    // Assert
    assert!(names.iter().all(|name| sources.join(format!("{name}.pcraft")).is_file()), "icons: {names:?}");
    assert!(names[0] != names[1] && names[1] == names[2], "icons: {names:?}");
}

/// Covers SETREE-043.
#[test]
fn linked_file_arrow_when_drawn_over_an_icon_should_be_one_we_drew() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    // Act
    let source = sources.join(format!("{LINKED_FILE_ARROW}.pcraft"));

    // Assert
    assert!(source.is_file());
}

/// Covers SETREE-042.
#[test]
fn node_icon_when_the_node_repeats_the_text_of_a_project_should_be_none() {
    // Act
    let name = node_icon(NodeKind::UnloadedProjectText);

    // Assert
    assert_eq!(name, None);
}

#[test]
fn node_icon_when_kinds_differ_in_meaning_should_tell_them_apart() {
    // Arrange
    let pairs = [
        (NodeKind::Project(ProjectKind::CSharp), NodeKind::Project(ProjectKind::Web)),
        (NodeKind::Project(ProjectKind::Web), NodeKind::Project(ProjectKind::Test)),
        (NodeKind::Folder, NodeKind::PropertiesFolder),
        (NodeKind::PropertiesFolder, NodeKind::WebRootFolder),
        (NodeKind::FailedProject, NodeKind::Project(ProjectKind::Other)),
        (NodeKind::Project(ProjectKind::Container), NodeKind::Project(ProjectKind::Other)),
        (NodeKind::FailedProject, NodeKind::UnloadedProject),
        (NodeKind::File(FileKind::CSharp), NodeKind::File(FileKind::Json)),
    ];

    for (first, second) in pairs {
        // Act
        let icons = (node_icon(first), node_icon(second));

        // Assert
        assert_ne!(icons.0, icons.1, "case: {first:?} and {second:?}");
    }
}
