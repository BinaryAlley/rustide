//! Unit tests for writing configurations into solution files (BUILDCONFIG-050).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{ProjectMapping, ProjectSelection, SolutionConfigurations, solution_file_edits::edit_solution_file};

/// A project with what it is built as in some pairs of a configuration and a platform of the solution.
type MappedProject<'name> = (PathBuf, Vec<(&'name str, &'name str, ProjectSelection)>);

/// Returns `names` as a list of owned names.
fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Returns what a project is built as: in its own `configuration` and `platform`, and whether at all.
fn selection(configuration: &str, platform: &str, is_built: bool) -> ProjectSelection {
    ProjectSelection { configuration: configuration.to_owned(), platform: platform.to_owned(), is_built }
}

/// Returns `configurations` and `platforms` with the projects in `mapped`, each of which has a selection for some of the pairs.
fn configurations_with(configurations: &[&str], platforms: &[&str], mapped: Vec<MappedProject<'_>>) -> SolutionConfigurations {
    let mappings: HashMap<PathBuf, ProjectMapping> = mapped
        .into_iter()
        .map(|(path, selections)| {
            let owned = selections.into_iter().map(|(configuration, platform, chosen)| (configuration.to_owned(), platform.to_owned(), chosen));
            (path, ProjectMapping::new(owned))
        })
        .collect();
    SolutionConfigurations::new(owned(configurations), owned(platforms), mappings)
}

/// Returns the configurations of a solution in `folder` with only Debug and Any CPU, whose project App has those same names.
fn matching_configurations(folder: &Path) -> SolutionConfigurations {
    let app = folder.join("App").join("App.csproj");
    configurations_with(&["Debug"], &["Any CPU"], vec![(app, vec![("Debug", "Any CPU", selection("Debug", "Any CPU", true))])])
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
    let app = folder.path().join("App").join("App.csproj");
    let selections = vec![("Debug", "Any CPU", selection("Debug", "AnyCPU", true)), ("Staging", "Any CPU", selection("Debug", "AnyCPU", true))];
    let configurations = configurations_with(&["Debug", "Staging"], &["Any CPU"], vec![(app, selections)]);

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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
    let configurations = configurations_with(&["Debug"], &["Any CPU", "x64"], Vec::new());

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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
    let configurations = configurations_with(&["Debug", "Release", "Staging"], &["Any CPU"], Vec::new());

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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

    // Act
    let result = edit_solution_file(&path, text, &matching_configurations(folder.path()));

    // Assert
    let error = result.expect_err("a broken section is not rewritten blindly");
    assert_eq!(error.to_string(), "the section SolutionConfigurationPlatforms has no end.");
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
    let lib = folder.path().join("Lib").join("Lib.csproj");
    let app = folder.path().join("App").join("App.csproj");
    let of_lib = vec![
        ("Debug", "Any CPU", selection("Release", "AnyCPU", false)),
        ("Release", "Any CPU", selection("Release", "AnyCPU", false)),
        ("Debug", "x64", selection("Debug", "AnyCPU", true)),
        ("Release", "x64", selection("Release", "AnyCPU", true)),
    ];
    let of_app = vec![
        ("Debug", "Any CPU", selection("Debug", "AnyCPU", true)),
        ("Release", "Any CPU", selection("Release", "AnyCPU", true)),
        ("Debug", "x64", selection("Debug", "AnyCPU", true)),
        ("Release", "x64", selection("Release", "AnyCPU", true)),
    ];
    let configurations = configurations_with(&["Debug", "Release"], &["Any CPU", "x64"], vec![(lib, of_lib), (app, of_app)]);

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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

    // Act
    let edited = edit_solution_file(&path, text, &matching_configurations(folder.path())).expect("the file can be edited");

    // Assert
    let configurations = edited.find("<Configurations>").expect("the element was added");
    let project = edited.find("<Project").expect("the project stays");
    assert!(configurations < project);
    assert!(edited.contains("<BuildType Name=\"Debug\" />"));
}

/// Covers BUILDCONFIG-050: a `.sln` file without `EndGlobal` gets both configuration sections at its end.
#[test]
fn edit_solution_file_when_sln_has_no_end_global_should_add_the_sections_at_the_end() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = "Microsoft Visual Studio Solution File, Format Version 12.00\n";
    let configurations = matching_configurations(folder.path());

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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
    let configurations = matching_configurations(folder.path());
    let single_line = "<Solution>\n  <Configurations><BuildType Name=\"Old\" /></Configurations>\n</Solution>\n";
    let unclosed = "<Solution>\n  <Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";

    // Act
    let replaced = edit_solution_file(&path, single_line, &configurations).expect("the file can be edited");
    let added = edit_solution_file(&path, unclosed, &configurations).expect("the file can be edited");

    // Assert
    assert!(!replaced.contains("Old"), "{replaced}");
    assert!(replaced.contains("<BuildType Name=\"Debug\" />"));
    assert!(added.find("<BuildType Name=\"Debug\" />").is_some_and(|at| added.find("<Project").is_some_and(|project| at < project)), "{added}");
}

/// Covers BUILDCONFIG-050: a `.slnx` project without a Path, one without a mapping and one whose mapping is empty are left as they are.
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
    let configurations = matching_configurations(folder.path());

    // Act
    let edited = edit_solution_file(&path, text, &configurations).expect("the file can be edited");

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
    let configurations = matching_configurations(folder.path());

    // Act
    let before_close = edit_solution_file(&path, "<Solution>\n</Solution>\n", &configurations).expect("the file can be edited");
    let empty = edit_solution_file(&path, "", &configurations).expect("the file can be edited");

    // Assert
    assert!(before_close.find("<Configurations>").is_some_and(|at| before_close.find("</Solution>").is_some_and(|end| at < end)), "{before_close}");
    assert!(empty.contains("<BuildType Name=\"Debug\" />"), "{empty}");
}

/// Covers BUILDCONFIG-050: without a rule a build takes the platform Any CPU of a project, whatever the platform of the solution is, so a platform of the same
/// name is written too. Any CPU itself needs no rule.
#[test]
fn edit_solution_file_when_a_slnx_project_has_the_platform_of_the_solution_should_write_a_rule_for_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let app = folder.path().join("App").join("App.csproj");
    let of_app = vec![("Debug", "Any CPU", selection("Debug", "Any CPU", true)), ("Debug", "x64", selection("Debug", "x64", true))];
    let configurations = configurations_with(&["Debug"], &["Any CPU", "x64"], vec![(app, of_app)]);

    // Act
    let edited =
        edit_solution_file(&path, "<Solution>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n", &configurations).expect("the file can be edited");

    // Assert
    let expected = "  <Project Path=\"App/App.csproj\">\n    <Platform Solution=\"Debug|x64\" Project=\"x64\" />\n  </Project>\n";
    assert!(edited.contains(expected), "{edited}");
}

/// Covers BUILDCONFIG-050: a project whose path has characters that XML escapes gets its rules as any other, and its path stays as it is written.
#[test]
fn edit_solution_file_when_the_path_of_a_slnx_project_is_escaped_should_still_find_the_project() {
    for (written, name) in [("Salt &amp; Pepper", "Salt & Pepper"), ("It&apos;s", "It's"), ("Caf&#xE9;", "Caf\u{E9}")] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.slnx");
        let project = folder.path().join(name).join("App.csproj");
        let configurations = configurations_with(&["Debug"], &["Any CPU"], vec![(project, vec![("Debug", "Any CPU", selection("Release", "Any CPU", true))])]);

        // Act
        let text = format!("<Solution>\n  <Project Path=\"{written}/App.csproj\" />\n</Solution>\n");
        let edited = edit_solution_file(&path, &text, &configurations).expect("the file can be edited");

        // Assert
        let expected = format!("  <Project Path=\"{written}/App.csproj\">\n    <BuildType Solution=\"Debug|Any CPU\" Project=\"Release\" />\n  </Project>\n");
        assert!(edited.contains(&expected), "case: {name}: {edited}");
    }
}

/// Covers BUILDCONFIG-050: a `.sln` file has backslashes in its paths on every system, and other programs may write slashes. Either way the project is found.
#[test]
fn edit_solution_file_when_a_sln_path_has_either_separator_should_find_the_project() {
    for written in ["Parts\\App\\App.csproj", "Parts/App/App.csproj", "Parts/App\\App.csproj"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.sln");
        let project = folder.path().join("Parts").join("App").join("App.csproj");
        let configurations = configurations_with(&["Debug"], &["x64"], vec![(project, vec![("Debug", "x64", selection("Debug", "x64", true))])]);
        let text = format!("Project(\"{{A}}\") = \"App\", \"{written}\", \"{{B}}\"\nEndProject\nGlobal\nEndGlobal\n");

        // Act
        let edited = edit_solution_file(&path, &text, &configurations).expect("the file can be edited");

        // Assert
        assert!(edited.contains("\t\t{B}.Debug|x64.ActiveCfg = Debug|x64\n"), "case: {written}: {edited}");
    }
}
