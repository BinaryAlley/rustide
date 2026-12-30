//! Unit tests for [`ProjectKind`].

use std::path::Path;

use rustide_host_protocol::EvaluatedProject;

use crate::ProjectKind;

/// Returns an evaluated project with the given flags and nothing else.
fn evaluated(is_web_project: bool, is_test_project: bool) -> EvaluatedProject {
    EvaluatedProject {
        is_web_project,
        is_test_project,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    }
}

#[test]
fn of_project_when_called_should_choose_the_kind_from_extension_and_evaluation() {
    // Arrange
    let web = evaluated(true, false);
    let test = evaluated(false, true);
    let library = evaluated(false, false);
    let cases = [
        ("C# project not evaluated yet", "Sample.App.csproj", None, ProjectKind::CSharp),
        ("C# library", "Sample.Library.csproj", Some(&library), ProjectKind::CSharp),
        ("web project", "Sample.App.CSPROJ", Some(&web), ProjectKind::Web),
        ("test project", "Sample.Tests.csproj", Some(&test), ProjectKind::Test),
        ("container project", "compose.dcproj", Some(&web), ProjectKind::Container),
        ("container project not evaluated yet", "compose.DCPROJ", None, ProjectKind::Container),
        ("project of another kind", "Sample.Database.sqlproj", Some(&test), ProjectKind::Other),
        ("name that only contains the extension", "dcproj", None, ProjectKind::Other),
    ];

    for (case, path, evaluation, expected) in cases {
        // Act
        let kind = ProjectKind::of_project(Path::new(path), evaluation);

        // Assert
        assert_eq!(kind, expected, "case: {case}");
    }
}
