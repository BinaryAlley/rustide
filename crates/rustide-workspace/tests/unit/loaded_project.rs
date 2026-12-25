//! Unit tests for [`LoadedProject`].

use std::{
    path::{Path, PathBuf},
    slice,
    sync::Arc,
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectItem, StartTarget};
use rustide_platform::is_same_path;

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
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: files.iter().map(item).collect(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        input_files: None,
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

/// Covers FILEOP-012: a file that the project names already, also in another spelling, is not there twice.
#[test]
fn with_items_when_the_project_has_the_file_in_another_spelling_should_follow_the_disk() {
    // Arrange
    let folder = project_path().parent().map_or_default(Path::to_path_buf);
    let listed = folder.join("ORDER.cs");
    let mut evaluation = evaluation_of(&[&listed]);
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: Vec::new() }];
    let project = LoadedProject::new(project_path(), evaluation);
    let added = folder.join("Order.cs");

    // Act
    let with_both = project.with_items(&[added.clone(), folder.join("New.cs")], &[]);
    let with_the_same = project.with_items(slice::from_ref(&listed), &[]);

    // Assert
    let count = with_both.map(|both| both.items.len());
    assert_eq!(count, Some(if is_same_path(&listed, &added) { 2 } else { 3 }));
    assert_eq!(with_the_same, None);
}

/// Covers STARTBAR-014: a project that builds a program, a web project and a test project can be started, a library cannot.
#[test]
fn can_be_started_when_projects_are_of_each_kind_should_tell_programs_web_and_test_projects_from_libraries() {
    // Arrange
    let target = StartTarget {
        command: "dotnet".to_owned(),
        arguments: vec!["App.dll".to_owned()],
        working_directory: "/solutions/App".to_owned(),
        is_console_program: true,
    };
    let cases = [
        ("a library", EvaluatedProject { ..evaluation_of(&[]) }, false),
        ("a program", EvaluatedProject { start_target: Some(target), ..evaluation_of(&[]) }, true),
        ("a web project", EvaluatedProject { is_web_project: true, ..evaluation_of(&[]) }, true),
        ("a test project", EvaluatedProject { is_test_project: true, ..evaluation_of(&[]) }, true),
    ];

    for (case, evaluation, expected) in cases {
        let project = LoadedProject::new(project_path(), evaluation);

        // Act
        let can_be_started = project.can_be_started();

        // Assert
        assert_eq!(can_be_started, expected, "case: {case}");
    }
}
