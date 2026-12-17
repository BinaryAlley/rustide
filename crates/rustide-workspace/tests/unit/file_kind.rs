//! Unit tests for [`FileKind`].

use std::path::Path;

use crate::FileKind;

#[test]
fn of_path_when_extension_is_known_should_return_its_kind_ignoring_case() {
    // Arrange
    let cases = [
        ("Customer.cs", FileKind::CSharp),
        ("appsettings.JSON", FileKind::Json),
        ("Directory.Build.props", FileKind::Xml),
        ("Strings.resx", FileKind::Xml),
        ("compose.yml", FileKind::Yaml),
        ("workflow.yaml", FileKind::Yaml),
        ("favicon.ico", FileKind::Image),
        ("Index.cshtml", FileKind::Razor),
        ("App.razor", FileKind::Razor),
        ("site.css", FileKind::Web),
        ("README.md", FileKind::Markdown),
        ("requests.http", FileKind::Http),
    ];

    for (name, expected) in cases {
        // Act
        let kind = FileKind::of_path(Path::new(name));

        // Assert
        assert_eq!(kind, expected, "case: {name}");
    }
}

#[test]
fn of_path_when_extension_is_unknown_or_missing_should_return_other() {
    // Arrange
    let cases = ["LICENSE", "archive.zip", ".gitignore", ""];

    for name in cases {
        // Act
        let kind = FileKind::of_path(Path::new(name));

        // Assert
        assert_eq!(kind, FileKind::Other, "case: {name:?}");
    }
}
