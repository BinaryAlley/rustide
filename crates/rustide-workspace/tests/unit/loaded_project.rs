//! Unit tests for [`LoadedProject`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{EvaluatedProject, ProjectItem};

use crate::LoadedProject;

/// Returns the project file of the project the tests load.
fn project_path() -> PathBuf {
    Path::new("/solutions").join("App").join("App.csproj")
}

/// Returns the evaluation of a project that holds `files`.
fn evaluation_of(files: &[&Path]) -> EvaluatedProject {
    let item = |path: &&Path| ProjectItem { item_type: "Compile".to_owned(), path: path.to_string_lossy().into_owned(), link: None, dependent_upon: None };
    EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        items: files.iter().map(item).collect(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
    }
}

#[test]
fn files_when_called_twice_should_return_the_projects_files_collected_once() {
    // Arrange
    let file = Path::new("/solutions").join("App").join("Program.cs");
    let project = LoadedProject::new(project_path(), evaluation_of(&[&file]));
    let first = Arc::clone(project.files());

    // Act
    let second = project.files();

    // Assert
    assert_eq!(second.iter().collect::<Vec<_>>(), [&file]);
    assert!(Arc::ptr_eq(&first, second), "every tree shares one set");
}

#[test]
fn eq_when_only_one_project_collected_its_files_should_compare_what_was_evaluated() {
    // Arrange
    let file = Path::new("/solutions").join("App").join("Program.cs");
    let collected = LoadedProject::new(project_path(), evaluation_of(&[&file]));
    assert_eq!(collected.files().len(), 1);
    let cases = [
        ("the same evaluation", LoadedProject::new(project_path(), evaluation_of(&[&file])), true),
        ("another evaluation", LoadedProject::new(project_path(), evaluation_of(&[])), false),
        ("another project file", LoadedProject::new(project_path().with_file_name("Other.csproj"), evaluation_of(&[&file])), false),
    ];

    for (case, other, expected) in cases {
        // Act
        let is_equal = collected == other;

        // Assert
        assert_eq!(is_equal, expected, "case: {case}");
    }
}
