//! Unit tests for [`ProjectModel`], as [`LoadedProject`] implements it for a .NET project.

use std::path::{Path, PathBuf};

use rustide_host_protocol::{EvaluatedProject, ItemPattern};

use crate::{LoadedProject, ProjectChange, ProjectModel, fixtures::project_of};

/// Returns the folder of the project the tests load.
fn project_folder() -> PathBuf {
    Path::new("/solutions").join("Sample.Library")
}

/// Returns the project evaluated as `project`.
fn loaded(project: EvaluatedProject) -> LoadedProject {
    LoadedProject::new(project_folder().join("Sample.Library.csproj"), project)
}

/// Returns a project that lists its files one by one.
fn listing_project() -> LoadedProject {
    loaded(EvaluatedProject { is_sdk_style: false, item_patterns: Vec::new(), ..project_of(&[]) })
}

/// Returns what adding the file `name`, written with `/` relative to the project's folder, needs.
fn change_for_file(project: &LoadedProject, name: &str) -> ProjectChange {
    project.change_for_adding(&[project_folder().join(name)], &[])
}

/// Returns the answer that the project leaves the folder out.
fn left_out() -> ProjectChange {
    ProjectChange::Impossible { reason: "Sample.Library leaves this folder out.".to_owned() }
}

/// Covers FILEOP-010 and FILEOP-091: a project that includes files by pattern needs no entry for a new one, whatever its extension.
#[test]
fn change_for_adding_when_a_pattern_takes_the_files_should_need_nothing() {
    // Arrange
    let project = loaded(project_of(&[]));
    let names =
        ["Order.cs", "Models/Old/Order.cs", "notes.txt", "README", ".gitignore", "Models/.editorconfig", "Labels.resx", "binary/Order.cs", "Größe/漢🦀.cs"];

    for name in names {
        // Act
        let change = change_for_file(&project, name);

        // Assert
        assert_eq!(change, ProjectChange::Nothing, "case: {name}");
    }
}

/// Covers the edge case "A new file would lie where the project leaves files out", and FILEOP-212 for Git's own data folder, which such a project never takes.
#[test]
fn change_for_adding_when_the_project_leaves_the_folder_out_should_say_so() {
    // Arrange
    let project = loaded(project_of(&[]));

    for name in ["bin/Debug/Order.cs", "obj/Order.cs", "bin/notes.txt", ".git/hooks/post-commit", "Models/.hidden/Order.cs"] {
        // Act
        let change = change_for_file(&project, name);

        // Assert
        assert_eq!(change, left_out(), "case: {name}");
    }
}

/// Covers FILEOP-012: the answer comes from the project's own patterns, not from what is usual.
#[test]
fn change_for_adding_when_the_project_has_its_own_patterns_should_follow_them() {
    // Arrange
    let pattern = |include: &str, exclude: &str| ItemPattern {
        item_type: "Compile".to_owned(),
        includes: vec![include.to_owned()],
        excludes: vec![exclude.to_owned(), "Old\\**".to_owned()],
    };
    let project = loaded(EvaluatedProject { item_patterns: vec![pattern("**/*.cs", "Old/**"), pattern("Pages\\**\\*.ht?l", "")], ..project_of(&[]) });

    // Act
    let changes = ["Order.cs", "Pages/Index.html", "Pages/Deep/Index.html", "Old/Order.cs"].map(|name| change_for_file(&project, name));

    // Assert
    assert_eq!(changes, [ProjectChange::Nothing, ProjectChange::Nothing, ProjectChange::Nothing, left_out()]);
}

/// Covers FILEOP-091: an entry would have to be written, because no folder of the project takes such a file or the project lists its files.
#[test]
fn change_for_adding_when_an_entry_is_needed_should_name_the_project_file() {
    // Arrange
    let project_file = project_folder().join("Sample.Library.csproj");
    let cases = [("a file every folder leaves out", loaded(project_of(&[])), "Order.user"), ("a project that lists its files", listing_project(), "Order.cs")];

    for (case, project, name) in cases {
        // Act
        let change = change_for_file(&project, name);

        // Assert
        assert_eq!(change, ProjectChange::Files { paths: vec![project_file.clone()] }, "case: {case}");
    }
}

/// Covers FILEOP-031 and FILEOP-091: an empty folder needs no entry where patterns decide, and one where files are listed.
#[test]
fn change_for_adding_when_only_folders_are_added_should_tell_the_projects_apart() {
    // Arrange
    let by_pattern = loaded(project_of(&[]));
    let folder = |name: &str| vec![project_folder().join(name)];

    // Act
    let taken = by_pattern.change_for_adding(&[], &folder("Data"));
    let refused = by_pattern.change_for_adding(&[], &folder("bin/Data"));
    let hidden = by_pattern.change_for_adding(&[], &folder(".git/hooks"));
    let listed = listing_project().change_for_adding(&[], &folder("Data"));

    // Assert
    assert_eq!(taken, ProjectChange::Nothing);
    assert_eq!(refused, left_out());
    assert_eq!(hidden, left_out());
    assert_eq!(listed, ProjectChange::Files { paths: vec![project_folder().join("Sample.Library.csproj")] });
}

/// Covers FILEOP-002: one item that cannot be added decides for all.
#[test]
fn change_for_adding_when_one_of_several_is_left_out_should_not_need_nothing() {
    // Arrange
    let project = loaded(project_of(&[]));

    // Act
    let change = project.change_for_adding(&[project_folder().join("Order.cs"), project_folder().join("obj/Line.cs")], &[]);

    // Assert
    assert_eq!(change, left_out());
}

/// Covers FILEOP-011 and FILEOP-022.
#[test]
fn first_file_name_when_called_should_be_that_of_a_class_only_in_a_csharp_project() {
    // Arrange
    let csharp = loaded(project_of(&[]));
    let other = LoadedProject::new(project_folder().join("Sample.Library.proj"), project_of(&[]));

    // Act
    let names = [csharp.first_file_name(1), csharp.first_file_name(12), other.first_file_name(1)];

    // Assert
    assert_eq!(names, ["Class1.cs", "Class12.cs", "File1.txt"]);
}
