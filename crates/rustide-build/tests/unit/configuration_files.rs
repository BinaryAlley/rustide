//! Unit tests for writing configuration changes into solution and project files (BUILDCONFIG-050).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rustide_workspace::{ProjectConfigurations, SolutionFile};

use crate::{
    configuration_files::{edit_project_file, edit_solution_file},
    configuration_model::{ConfigurationModel, CopiedName, ModelProject},
};

/// Returns a model of `solution` whose projects have `Debug`/`Release` and `AnyCPU`.
fn model_of(solution: &SolutionFile) -> ConfigurationModel {
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["AnyCPU".to_owned()]);
    let projects: HashMap<PathBuf, ProjectConfigurations> = solution.project_paths().into_iter().map(|project| (project, own.clone())).collect();
    ConfigurationModel::from_solution(solution, &HashMap::new(), &projects, &HashMap::new(), None)
}

/// Covers BUILDCONFIG-050: a `.sln` file keeps its comments, other sections, order and line endings when its configuration sections change.
#[test]
fn edit_solution_file_when_sln_changes_should_keep_the_rest_of_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = concat!(
        "Microsoft Visual Studio Solution File, Format Version 12.00\r\n",
        "# Visual Studio Version 17\r\n",
        "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"App\", \"App\\App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\r\n",
        "EndProject\r\n",
        "Global\r\n",
        "\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\r\n",
        "\t\tDebug|Any CPU = Debug|Any CPU\r\n",
        "\t\t# a comment inside\r\n",
        "\tEndGlobalSection\r\n",
        "\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\r\n",
        "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.ActiveCfg = Debug|AnyCPU\r\n",
        "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.Build.0 = Debug|AnyCPU\r\n",
        "\tEndGlobalSection\r\n",
        "\tGlobalSection(SolutionProperties) = preSolution\r\n",
        "\t\tHideSolutionNode = FALSE\r\n",
        "\tEndGlobalSection\r\n",
        "EndGlobal\r\n",
    );
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let mut model = model_of(&solution);

    // Act
    model.create_configuration("Staging", Some("Debug"), false).expect("the name is allowed");
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    assert!(edited.ends_with("\r\n"), "the file keeps its trailing newline");
    assert!(edited.contains("# Visual Studio Version 17\r\n"));
    assert!(edited.contains("\t\t# a comment inside\r\n"), "a comment inside the changed section stays");
    assert!(edited.contains("\tGlobalSection(SolutionProperties) = preSolution\r\n\t\tHideSolutionNode = FALSE\r\n\tEndGlobalSection\r\n"));
    assert!(edited.contains("\t\tStaging|Any CPU = Staging|Any CPU\r\n"));
    assert!(edited.contains("\t\t{11111111-1111-1111-1111-111111111111}.Staging|Any CPU.ActiveCfg = Debug|AnyCPU\r\n"));
    assert!(edited.contains("\t\t{11111111-1111-1111-1111-111111111111}.Staging|Any CPU.Build.0 = Debug|AnyCPU\r\n"));
    assert!(!edited.contains("\r\r\n"));
}

/// Covers BUILDCONFIG-050: a `.sln` file keeps LF line endings and has no CRLF introduced.
#[test]
fn edit_solution_file_when_sln_uses_line_feeds_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = "Microsoft Visual Studio Solution File, Format Version 12.00\nGlobal\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tDebug|Any CPU = Debug|Any CPU\n\tEndGlobalSection\nEndGlobal\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let mut model = model_of(&solution);

    // Act
    model.create_platform("x64", None, false).expect("the name is allowed");
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    assert!(!edited.contains('\r'));
    assert!(edited.contains("\t\tDebug|x64 = Debug|x64\n"));
}

/// Covers BUILDCONFIG-050: a `.sln` file that lacks a configuration section gets one before `EndGlobal`.
#[test]
fn edit_solution_file_when_sln_lacks_a_section_should_add_it_before_end_global() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = "Microsoft Visual Studio Solution File, Format Version 12.00\nGlobal\n\tGlobalSection(SolutionProperties) = preSolution\n\t\tHideSolutionNode = FALSE\n\tEndGlobalSection\nEndGlobal\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let mut model = model_of(&solution);

    // Act
    model.create_configuration("Staging", None, false).expect("the name is allowed");
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    let added = edited.find("GlobalSection(SolutionConfigurationPlatforms)").expect("the section was added");
    let end_global = edited.rfind("\nEndGlobal").expect("EndGlobal stays");
    assert!(added < end_global);
    assert!(edited.contains("GlobalSection(ProjectConfigurationPlatforms)"));
}

/// Covers BUILDCONFIG-050: a `.sln` file with no `EndGlobalSection` for a section is reported and left alone.
#[test]
fn edit_solution_file_when_a_section_has_no_end_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = "Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tDebug|Any CPU = Debug|Any CPU\nEndGlobal\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let model = model_of(&solution);

    // Act
    let result = edit_solution_file(&path, text, &model);

    // Assert
    assert!(result.is_err(), "a broken section is not rewritten blindly");
}

/// Covers BUILDCONFIG-050: a `.slnx` file's Configurations are rewritten and only differing mappings are written into projects.
#[test]
fn edit_solution_file_when_slnx_changes_should_rewrite_configurations_and_project_rules() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = concat!(
        "<Solution>\n",
        "  <!-- keep this comment -->\n",
        "  <Configurations>\n",
        "    <BuildType Name=\"Debug\" />\n",
        "    <BuildType Name=\"Release\" />\n",
        "    <Platform Name=\"Any CPU\" />\n",
        "  </Configurations>\n",
        "  <Folder Name=\"/src/\">\n",
        "    <Project Path=\"App/App.csproj\" />\n",
        "  </Folder>\n",
        "  <Project Path=\"Lib/Lib.csproj\">\n",
        "    <Build Project=\"false\" />\n",
        "  </Project>\n",
        "</Solution>\n",
    );
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let lib = folder.path().join("Lib").join("Lib.csproj");
    let app = folder.path().join("App").join("App.csproj");

    // Act
    model.set_project_context(&lib, "Release", "AnyCPU", false).expect("the project has those names");
    model.set_project_context(&app, "Debug", "AnyCPU", true).expect("the project has those names");
    model.create_platform("x64", None, false).expect("the name is allowed");
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    assert!(edited.contains("<!-- keep this comment -->"));
    assert!(
        edited.contains("<BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />")
    );
    assert!(edited.contains("<Platform Solution=\"Debug|Any CPU\" Project=\"AnyCPU\" />"), "{edited}");
    assert!(edited.contains("<BuildType Solution=\"Debug|Any CPU\" Project=\"Release\" />"), "{edited}");
    assert!(edited.contains("<Build Solution=\"Debug|Any CPU\" Project=\"false\" />"), "{edited}");
    assert!(edited.contains("<Platform Solution=\"Release|x64\" Project=\"AnyCPU\" />"), "{edited}");
    assert!(edited.ends_with("</Solution>\n"));
}

/// Covers BUILDCONFIG-050: a `.slnx` file without a Configurations element gets one before its first project.
#[test]
fn edit_solution_file_when_slnx_lacks_configurations_should_add_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let model = model_of(&solution);

    // Act
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    let configurations = edited.find("<Configurations>").expect("the element was added");
    let project = edited.find("<Project").expect("the project stays");
    assert!(configurations < project);
    assert!(edited.contains("<BuildType Name=\"Debug\" />"));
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

/// Returns a model of a solution in `folder` with only Debug and Any CPU, whose project App has those same names.
fn matching_model(folder: &Path) -> ConfigurationModel {
    let path = folder.join("Demo.slnx");
    let text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let app = folder.join("App").join("App.csproj");
    let own = ProjectConfigurations::new(vec!["Debug".to_owned()], vec!["Any CPU".to_owned()]);
    ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::from([(app, own)]), &HashMap::new(), None)
}

/// Covers BUILDCONFIG-050: a `.sln` file without `EndGlobal` gets both configuration sections at its end.
#[test]
fn edit_solution_file_when_sln_has_no_end_global_should_add_the_sections_at_the_end() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = "Microsoft Visual Studio Solution File, Format Version 12.00\n";
    let model = matching_model(folder.path());

    // Act
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    assert!(edited.contains("GlobalSection(SolutionConfigurationPlatforms)"));
    assert!(edited.contains("GlobalSection(ProjectConfigurationPlatforms)"));
    assert!(edited.contains("\t\tDebug|Any CPU = Debug|Any CPU"));
}

/// Covers BUILDCONFIG-050: a `.slnx` Configurations element written on one line is replaced whole, and an unclosed one gets the new element before it.
#[test]
fn edit_solution_file_when_slnx_configurations_are_unusual_should_still_replace_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let model = matching_model(folder.path());
    let single_line = "<Solution>\n  <Configurations><BuildType Name=\"Old\" /></Configurations>\n</Solution>\n";
    let unclosed = "<Solution>\n  <Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";

    // Act
    let replaced = edit_solution_file(&path, single_line, &model).expect("the file can be edited");
    let added = edit_solution_file(&path, unclosed, &model).expect("the file can be edited");

    // Assert
    assert!(!replaced.contains("Old"), "{replaced}");
    assert!(replaced.contains("<BuildType Name=\"Debug\" />"));
    assert!(added.find("<BuildType Name=\"Debug\" />").is_some_and(|at| added.find("<Project").is_some_and(|project| at < project)), "{added}");
}

/// Covers BUILDCONFIG-050: a `.slnx` project without a Path, one the model does not know and one whose mapping is empty are left as they are.
#[test]
fn edit_solution_file_when_slnx_projects_need_no_mapping_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = concat!(
        "<Solution>\n",
        "  <Configurations>\n",
        "    <BuildType Name=\"Debug\" />\n",
        "    <Platform Name=\"Any CPU\" />\n",
        "  </Configurations>\n",
        "  <Project Name=\"no-path\" />\n",
        "  <Project Path=\"Other/Other.csproj\" />\n",
        "  <Project Path=\"App/App.csproj\" />\n",
        "</Solution>\n",
    );
    let model = matching_model(folder.path());

    // Act
    let edited = edit_solution_file(&path, text, &model).expect("the file can be edited");

    // Assert
    assert!(edited.contains("<Project Name=\"no-path\" />"), "{edited}");
    assert!(edited.contains("<Project Path=\"Other/Other.csproj\" />"), "{edited}");
    assert!(edited.contains("<Project Path=\"App/App.csproj\" />"), "an empty mapping stays self-closing: {edited}");
}

/// Covers BUILDCONFIG-050: a `.slnx` file without Configurations and without a project or closing Solution still gets them.
#[test]
fn edit_solution_file_when_slnx_has_no_place_for_configurations_should_still_add_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let model = matching_model(folder.path());

    // Act
    let before_close = edit_solution_file(&path, "<Solution>\n</Solution>\n", &model).expect("the file can be edited");
    let empty = edit_solution_file(&path, "", &model).expect("the file can be edited");

    // Assert
    assert!(before_close.find("<Configurations>").is_some_and(|at| before_close.find("</Solution>").is_some_and(|end| at < end)), "{before_close}");
    assert!(empty.contains("<BuildType Name=\"Debug\" />"), "{empty}");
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
