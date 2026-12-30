//! Unit tests for icon asset paths.

use rustide_workspace::{FileKind, ProjectKind, Severity};

use crate::{file_icon, icon::project_kind_picture_path, icon_asset_path, project_icon, severity_icon};

#[test]
fn icon_asset_path_when_scale_differs_should_pick_the_smallest_size_that_is_large_enough() {
    // Arrange
    let cases = [(1.0, 16), (1.25, 20), (1.5, 24), (1.75, 32), (2.0, 32), (3.0, 48), (4.0, 48)];

    for (scale_factor, size) in cases {
        // Act
        let path = icon_asset_path("close", scale_factor);

        // Assert
        assert_eq!(path, format!("icons/{size}/close.png"), "case: {scale_factor}");
    }
}

#[test]
fn icon_asset_path_when_an_icon_is_drawn_at_half_size_should_pick_its_own_export() {
    // Arrange
    let cases = [(0.5, 8), (0.625, 10), (0.75, 12), (1.0, 16), (1.5, 24)];

    for (scale_factor, size) in cases {
        // Act
        let path = icon_asset_path("status-plus", scale_factor);

        // Assert
        assert_eq!(path, format!("icons/{size}/status-plus.png"), "case: {scale_factor}");
    }
}

/// Covers NEWPROJ-070: a picture is never drawn from a smaller one, as long as there is a larger one.
#[test]
fn project_kind_picture_path_when_the_size_differs_should_pick_the_smallest_one_that_is_large_enough() {
    // Arrange
    let cases = [(20.0, 28), (28.0, 28), (28.5, 35), (42.0, 42), (56.0, 56), (84.0, 84), (112.0, 84)];

    for (size, expected) in cases {
        // Act
        let path = project_kind_picture_path("console", size);

        // Assert
        assert_eq!(path, format!("icons/project-kinds/{expected}/console.png"), "case: {size}");
    }
}

#[test]
fn file_icon_when_given_each_file_kind_should_name_an_exported_icon() {
    // Arrange
    let cases = [
        (FileKind::CSharp, "csharp-file"),
        (FileKind::Json, "json-file"),
        (FileKind::Yaml, "yaml-file"),
        (FileKind::Image, "image-file"),
        (FileKind::Xml, "file"),
        (FileKind::Razor, "file"),
        (FileKind::Web, "file"),
        (FileKind::Markdown, "markdown-file"),
        (FileKind::Http, "http-file"),
        (FileKind::Other, "file"),
    ];

    for (kind, expected) in cases {
        // Act
        let name = file_icon(kind);

        // Assert
        assert_eq!(name, expected, "case: {kind:?}");
    }
}

#[test]
fn severity_icon_when_given_each_severity_should_name_its_own_icon() {
    assert_eq!([Severity::Error, Severity::Warning, Severity::Message].map(severity_icon), ["error", "warning", "message"]);
}

/// Covers DOCWELL-042 and SETREE-046: each project kind names the icon the project list shows.
#[test]
fn project_icon_when_given_each_project_kind_should_name_its_own_icon() {
    // Arrange
    let cases = [
        (ProjectKind::CSharp, "csharp-project"),
        (ProjectKind::Web, "web-project"),
        (ProjectKind::Test, "test-project"),
        (ProjectKind::Container, "container-project"),
        (ProjectKind::Other, "project-reference"),
    ];

    for (kind, expected) in cases {
        // Act
        let name = project_icon(kind);

        // Assert
        assert_eq!(name, expected, "case: {kind:?}");
    }
}
