//! Unit tests for writing configuration changes into project files (BUILDCONFIG-050).

use std::{collections::HashMap, path::PathBuf};

use rustide_workspace::{ProjectConfigurations, SolutionFile};

use crate::{
    configuration_files::edit_project_file,
    configuration_model::{ConfigurationModel, CopiedName, ModelProject},
};

/// Returns a model of `solution` whose projects have `Debug`/`Release` and `AnyCPU`.
fn model_of(solution: &SolutionFile) -> ConfigurationModel {
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["AnyCPU".to_owned()]);
    let projects: HashMap<PathBuf, ProjectConfigurations> = solution.project_paths().into_iter().map(|project| (project, own.clone())).collect();
    ConfigurationModel::from_solution(solution, &HashMap::new(), &projects, &HashMap::new(), None)
}

/// Covers BUILDCONFIG-050: a project file keeps its comments and line endings, and its Configurations and Platforms properties are updated.
#[test]
fn edit_project_file_when_names_change_should_update_properties_and_keep_the_rest() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
        "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n",
        "  <!-- a comment -->\r\n",
        "  <PropertyGroup>\r\n",
        "    <Configurations>Debug;Release</Configurations>\r\n",
        "    <Platforms>AnyCPU;x64</Platforms>\r\n",
        "    <OutputType>Exe</OutputType>\r\n",
        "  </PropertyGroup>\r\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'\">\r\n",
        "    <DefineConstants>DEBUG;TRACE</DefineConstants>\r\n",
        "  </PropertyGroup>\r\n",
        "</Project>\r\n",
    );
    let solution_path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&solution_path, solution_text).expect("the solution text is valid");
    let app_path = folder.path().join("App").join("App.csproj");
    let own = HashMap::from([(app_path, ProjectConfigurations::parse(text).expect("the project text is valid"))]);
    let mut model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &own, &HashMap::new(), None);
    let app = model.projects.first().cloned().expect("the solution has its project");

    // Act
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    let project = model.project(&app.path).expect("the project exists").clone();
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<!-- a comment -->"));
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"));
    assert!(edited.contains("<Platforms>AnyCPU;x64</Platforms>"));
    assert!(edited.contains("<OutputType>Exe</OutputType>"));
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Staging|AnyCPU'\""), "a group for the copied configuration is added: {edited}");
    assert!(edited.contains("<DefineConstants>DEBUG;TRACE</DefineConstants>"));
    assert!(edited.ends_with("\r\n"));
    assert!(!edited.contains("\r\r\n"));
}

/// Covers BUILDCONFIG-050: a project file without configuration properties gets them in its first `PropertyGroup`.
#[test]
fn edit_project_file_when_properties_are_missing_should_add_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <TargetFramework>net11.0</TargetFramework>\n  </PropertyGroup>\n</Project>\n";
    let solution_path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&solution_path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let lib = model.projects.first().cloned().expect("the project exists");

    // Act
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.project(&lib.path).expect("the project exists").clone();
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"));
    assert!(edited.contains("<Platforms>AnyCPU</Platforms>"));
    assert!(edited.contains("<TargetFramework>net11.0</TargetFramework>"));
}

/// Covers BUILDCONFIG-050: an unchanged project file is returned as it is.
#[test]
fn edit_project_file_when_nothing_changed_should_return_the_same_text() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let model = model_of(&solution);
    let project = model.projects.first().expect("the project exists");

    // Act
    let edited = edit_project_file("<Project />", project);

    // Assert
    assert_eq!(edited, "<Project />");
}

/// Covers BUILDCONFIG-050: a project file with no `PropertyGroup`, a self-closing one, or a single-line one gets its configuration properties inserted.
#[test]
fn edit_project_file_when_property_groups_are_unusual_should_insert_the_properties() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let added = edit_project_file("<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n", &project);
    let self_closing = edit_project_file("<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup />\n</Project>\n", &project);
    let single_line = edit_project_file(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup>\n</Project>\n",
        &project,
    );

    // Assert
    for edited in [&added, &self_closing, &single_line] {
        assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"), "{edited}");
        assert!(edited.contains("<Platforms>AnyCPU</Platforms>"), "{edited}");
    }
    assert!(added.contains("<PropertyGroup>\n    <Configurations>"), "{added}");
    assert!(self_closing.contains("<PropertyGroup>"), "{self_closing}");
    assert!(!self_closing.contains("/>"), "{self_closing}");
    assert!(single_line.contains("<TargetFramework>net11.0</TargetFramework>"), "{single_line}");
}

/// Covers BUILDCONFIG-050: self-closing Configurations and Platforms elements are filled in place.
#[test]
fn edit_project_file_when_properties_are_empty_elements_should_fill_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");
    let text = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations />\n    <Platforms/>\n  </PropertyGroup>\n</Project>\n";

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"), "{edited}");
    assert!(edited.contains("<Platforms>AnyCPU</Platforms>"), "{edited}");
}

/// Covers BUILDCONFIG-050: a copied configuration without a platform and a copied platform with one get their conditions changed on the right side.
#[test]
fn edit_project_file_when_copying_conditions_should_change_configuration_and_platform_conditions() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup>\n",
        "    <Configurations>Debug;Release</Configurations>\n",
        "    <Platforms>AnyCPU</Platforms>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == 'Debug'\">\n",
        "    <DefineConstants>CFG</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'\">\n",
        "    <DefineConstants>PLAT</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    model.create_platform("ARM64", Some("Any CPU"), true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("Condition=\"'$(Configuration)' == 'Staging'\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Staging|AnyCPU'\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Debug|ARM64'\""), "{edited}");
    assert!(edited.contains("<Platforms>AnyCPU;ARM64</Platforms>"), "{edited}");
}

/// Covers BUILDCONFIG-050: a copied group whose condition is not quoted or has no closing quote is copied as it is.
#[test]
fn edit_project_file_when_conditions_are_malformed_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup>\n",
        "    <Configurations>Debug;Release</Configurations>\n",
        "    <Platforms>AnyCPU</Platforms>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == Debug\">\n",
        "    <DefineConstants>UNQUOTED</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == 'Debug\">\n",
        "    <DefineConstants>UNCLOSED</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("Condition=\"'$(Configuration)' == Debug\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)' == 'Debug\""), "{edited}");
    assert!(edited.contains("<DefineConstants>UNQUOTED</DefineConstants>"), "{edited}");
}

/// Returns a project whose own configurations differ from the initial ones.
fn dirty_project(own: ProjectConfigurations, copied_configurations: Vec<CopiedName>, copied_platforms: Vec<CopiedName>) -> ModelProject {
    ModelProject {
        path: PathBuf::from("App.csproj"),
        name: "App".to_owned(),
        own,
        initial_configurations: vec!["Debug".to_owned()],
        initial_platforms: vec!["AnyCPU".to_owned()],
        copied_configurations,
        copied_platforms,
        is_usable: true,
    }
}

/// Covers adversarial input: copied groups with no matching or no closed condition group are skipped and the other properties still change.
#[test]
fn edit_project_file_when_copied_groups_are_missing_or_unclosed_should_skip_them() {
    // Arrange
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Open|AnyCPU'\">\n",
        "    <DefineConstants>OPEN</DefineConstants>\n",
        "  <PropertyGroup>\n",
        "    <TargetFramework>net11.0</TargetFramework>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    let project = dirty_project(
        ProjectConfigurations::new(vec!["Debug".to_owned(), "Staging".to_owned()], vec!["AnyCPU".to_owned()]),
        vec![
            CopiedName { name: "Staging".to_owned(), copied_from: Some("Open".to_owned()) },
            CopiedName { name: "Ghost".to_owned(), copied_from: Some("Missing".to_owned()) },
        ],
        Vec::new(),
    );

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert_eq!(edited.matches("<DefineConstants>OPEN</DefineConstants>").count(), 1, "the unclosed group is not copied");
    assert!(edited.contains("<Configurations>Debug;Staging</Configurations>"), "{edited}");
}

/// Returns the project App with a new configuration Staging that copies nothing.
fn project_with_staging() -> ModelProject {
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Staging".to_owned()], vec!["AnyCPU".to_owned()]);
    dirty_project(own, Vec::new(), Vec::new())
}

/// Covers BUILDCONFIG-050: the names of the configurations hold for the whole project, so they are not written where a condition, a target or a comment
/// decides whether they are there.
#[test]
fn edit_project_file_when_the_first_group_does_not_always_hold_should_write_the_names_elsewhere() {
    let cases = [
        ("a condition", "  <PropertyGroup Condition=\"'$(OS)' == 'Unix'\">\n    <DefineConstants>UNIX</DefineConstants>\n  </PropertyGroup>\n"),
        ("a target", "  <Target Name=\"Prepare\">\n    <PropertyGroup>\n      <IsPrepared>true</IsPrepared>\n    </PropertyGroup>\n  </Target>\n"),
        ("a comment", "  <!--\n  <PropertyGroup>\n  </PropertyGroup>\n  -->\n"),
    ];
    let mut wrong = Vec::new();
    for (case, first) in cases {
        // Arrange
        let text = format!(
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n{first}  <PropertyGroup>\n    <TargetFramework>net11.0</TargetFramework>\n  </PropertyGroup>\n</Project>\n"
        );

        // Act
        let edited = edit_project_file(&text, &project_with_staging());

        if !edited.contains("<Configurations>Debug;Staging</Configurations>") || !edited.contains(first) {
            wrong.push(format!("{case}: {edited}"));
        }
    }

    // Assert
    assert!(wrong.is_empty(), "the names stand where they do not always hold:\n{}", wrong.join("\n"));
}

/// Covers BUILDCONFIG-050: a comment that shows the property stays as it is.
#[test]
fn edit_project_file_when_the_property_is_in_a_comment_should_keep_the_comment() {
    // Arrange
    let comment = "    <!-- before: <Configurations>Debug;Old</Configurations> -->\n";
    let text = format!("<Project>\n  <PropertyGroup>\n{comment}    <Configurations>Debug</Configurations>\n  </PropertyGroup>\n</Project>\n");

    // Act
    let edited = edit_project_file(&text, &project_with_staging());

    // Assert
    assert!(edited.contains("    <Configurations>Debug;Staging</Configurations>\n"), "{edited}");
    assert!(edited.contains(comment), "{edited}");
}

/// Covers BUILDCONFIG-050: a project file whose lines end differently keeps the ending of every line that does not change.
#[test]
fn edit_project_file_when_line_endings_are_mixed_should_keep_each() {
    // Arrange
    let text =
        "<Project>\r\n  <!-- one -->\n  <!-- two -->\r\n  <PropertyGroup>\r\n    <Configurations>Debug</Configurations>\r\n  </PropertyGroup>\r\n</Project>\n";

    // Act
    let edited = edit_project_file(text, &project_with_staging());

    // Assert
    assert!(edited.contains("  <!-- one -->\n  <!-- two -->\r\n"), "{edited:?}");
}
