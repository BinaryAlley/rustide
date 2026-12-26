//! Unit tests for writing configurations into solution files (BUILDCONFIG-050).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use proptest::prelude::*;

use crate::{
    ConfigurationRenames, ProjectMapping, ProjectSelection, SolutionConfigurations, SolutionFile, SolutionFileEditError, change_solution_file,
    solution_file_edits::edit_solution_file,
};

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

/// The `.slnx` file of the tests below, with `app` as the line of the project App and a project that another line closes further down.
fn solution_with_app(app: &str) -> String {
    [
        "<Solution>",
        "  <Configurations>",
        "    <BuildType Name=\"Debug\" />",
        "    <Platform Name=\"Any CPU\" />",
        "  </Configurations>",
        app,
        "  <Folder Name=\"/Tools/\">",
        "    <Project Path=\"Other/Other.csproj\" />",
        "  </Folder>",
        "  <Project Path=\"Last/Last.csproj\">",
        "    <Deploy />",
        "  </Project>",
        "</Solution>",
        "",
    ]
    .join("\n")
}

/// Returns the configurations of a solution in `folder` with only Debug and Any CPU, which builds its project App in Release.
fn app_in_release(folder: &Path) -> SolutionConfigurations {
    let app = folder.join("App").join("App.csproj");
    configurations_with(&["Debug"], &["Any CPU"], vec![(app, vec![("Debug", "Any CPU", selection("Release", "Any CPU", true))])])
}

/// Covers BUILDCONFIG-050: however the element of a project is written, the other projects and folders of a `.slnx` file stay.
#[test]
fn edit_solution_file_when_a_slnx_project_is_written_unusually_should_keep_the_other_projects() {
    let cases = [
        ("closed in its line", "  <Project Path=\"App/App.csproj\"><BuildType Project=\"Release\" /></Project>"),
        ("a comment behind it", "  <Project Path=\"App/App.csproj\" /> <!-- the program -->"),
        ("a folder behind it", "  <Project Path=\"App/App.csproj\" /><Folder Name=\"/Docs/\" />"),
    ];
    let mut lost = Vec::new();
    for (case, app) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.slnx");
        let text = solution_with_app(app);

        // Act
        let edited = edit_solution_file(&path, &text, &app_in_release(folder.path())).expect("the file can be edited");

        let expected = ["App/App.csproj", "<Folder Name=\"/Tools/\">", "Other/Other.csproj", "Last/Last.csproj", "<Deploy />"];
        lost.extend(expected.into_iter().filter(|kept| !edited.contains(kept)).map(|kept| format!("{case}: {kept} is lost: {edited}")));
    }

    // Assert
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// Covers BUILDCONFIG-050: of the children of a `.slnx` project only its rules for configurations change. What it depends on, its properties, whether it is
/// deployed and its comments stay.
#[test]
fn edit_solution_file_when_a_slnx_project_has_other_children_should_keep_them() {
    let mut lost = Vec::new();
    for kept in ["<BuildDependency Project=\"Other/Other.csproj\" />", "<Deploy />", "<Properties Name=\"Notes\" />", "<!-- built first -->"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.slnx");
        let text = solution_with_app(&format!("  <Project Path=\"App/App.csproj\">\n    {kept}\n  </Project>"));

        // Act
        let edited = edit_solution_file(&path, &text, &app_in_release(folder.path())).expect("the file can be edited");

        let of_app = edited.split("App/App.csproj").nth(1).and_then(|rest| rest.split("</Project>").next()).unwrap_or_default();
        if !of_app.contains(kept) {
            lost.push(kept);
        }
    }

    // Assert
    assert!(lost.is_empty(), "these are lost: {lost:?}");
}

/// Covers BUILDCONFIG-050: of the `<Configurations>` of a `.slnx` file only the names change. The rules for kinds of projects and the comments stay.
#[test]
fn edit_solution_file_when_slnx_configurations_have_other_children_should_keep_them() {
    let mut lost = Vec::new();
    for kept in ["<ProjectType TypeId=\"11111111-1111-1111-1111-111111111111\" Extension=\".sample\" />", "<!-- for the server -->"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.slnx");
        let text = solution_with_app("  <Project Path=\"App/App.csproj\" />").replace("  </Configurations>", &format!("    {kept}\n  </Configurations>"));

        // Act
        let edited = edit_solution_file(&path, &text, &app_in_release(folder.path())).expect("the file can be edited");

        if !edited.contains(kept) {
            lost.push(kept);
        }
    }

    // Assert
    assert!(lost.is_empty(), "these are lost: {lost:?}");
}

/// Covers BUILDCONFIG-050: a rule that was changed is written however the file writes the path of the project, or the file is refused. It is never left out
/// without a word.
#[test]
fn edit_solution_file_when_a_slnx_project_is_quoted_or_broken_differently_should_write_its_rule() {
    let cases = [
        ("single quotes", "  <Project Path='App/App.csproj' />"),
        ("a space before the value", "  <Project Path = \"App/App.csproj\" />"),
        ("the attribute in the next line", "  <Project\n    Path=\"App/App.csproj\" />"),
        ("behind another element", "  <Folder Name=\"/Docs/\" /><Project Path=\"App/App.csproj\" />"),
    ];
    let mut unwritten = Vec::new();
    for (case, app) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Demo.slnx");

        // Act
        let edited = edit_solution_file(&path, &solution_with_app(app), &app_in_release(folder.path()));

        if edited.is_ok_and(|text| !text.contains("Project=\"Release\"")) {
            unwritten.push(case);
        }
    }

    // Assert
    assert!(unwritten.is_empty(), "the rule is left out without a word: {unwritten:?}");
}

/// Covers BUILDCONFIG-050: a project in a comment is no project, so its comment stays as it is.
#[test]
fn edit_solution_file_when_a_slnx_project_is_commented_out_should_keep_the_comment() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let comment = "  <!--\n  <Project Path=\"App/App.csproj\" />\n  -->";

    // Act
    let edited = edit_solution_file(&path, &solution_with_app(comment), &app_in_release(folder.path())).expect("the file can be edited");

    // Assert
    assert!(edited.contains(comment), "{edited}");
}

/// Covers BUILDCONFIG-050: a `.sln` file keeps what it says of deploying a project, and all it says of a project that nobody changed, such as one that another
/// program has added since the solution was opened.
#[test]
fn edit_solution_file_when_sln_has_other_project_rules_should_keep_them() {
    // Arrange
    let of_app = "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.Deploy.0 = Debug|Any CPU";
    let of_other = "\t\t{22222222-2222-2222-2222-222222222222}.Debug|Any CPU.ActiveCfg = Special|Any CPU";
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.sln");
    let text = [
        "Project(\"{A}\") = \"App\", \"App\\App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"",
        "EndProject",
        "Project(\"{A}\") = \"Other\", \"Other\\Other.csproj\", \"{22222222-2222-2222-2222-222222222222}\"",
        "EndProject",
        "Global",
        "\tGlobalSection(SolutionConfigurationPlatforms) = preSolution",
        "\t\tDebug|Any CPU = Debug|Any CPU",
        "\tEndGlobalSection",
        "\tGlobalSection(ProjectConfigurationPlatforms) = postSolution",
        "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.ActiveCfg = Debug|Any CPU",
        of_app,
        of_other,
        "\tEndGlobalSection",
        "EndGlobal",
        "",
    ]
    .join("\r\n");

    // Act
    let edited = edit_solution_file(&path, &text, &app_in_release(folder.path())).expect("the file can be edited");

    // Assert
    assert!(edited.contains("Debug|Any CPU.ActiveCfg = Release|Any CPU"), "{edited}");
    let is_there = |rule: &str| edited.contains(rule.split(" = ").next().unwrap_or(rule));
    assert_eq!((is_there(of_app), is_there(of_other)), (true, true), "deploying and a project without a mapping: {edited}");
}

/// Covers BUILDCONFIG-050: a file whose lines end differently, as after a merge, keeps the ending of every line that does not change, in both formats.
#[test]
fn edit_solution_file_when_line_endings_are_mixed_should_keep_each() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let slnx = "<Solution>\r\n  <!-- one -->\n  <!-- two -->\r\n  <Project Path=\"App/App.csproj\" />\r\n</Solution>\n";
    let sln = "\r\n# one\n# two\r\nProject(\"{A}\") = \"App\", \"App\\App.csproj\", \"{B}\"\r\nEndProject\r\nGlobal\r\nEndGlobal\n";
    for (name, text, kept) in [("Demo.slnx", slnx, "  <!-- one -->\n  <!-- two -->\r\n"), ("Demo.sln", sln, "\r\n# one\n# two\r\n")] {
        // Act
        let edited = edit_solution_file(&folder.path().join(name), text, &app_in_release(folder.path())).expect("the file can be edited");

        // Assert
        assert!(edited.contains(kept), "case: {name}: {edited:?}");
    }
}

/// Returns the configurations of the solution file at `path`, whose text is `text`.
fn read_configurations(path: &Path, text: &str) -> SolutionConfigurations {
    SolutionFile::parse(path, text).expect("the solution can be read").configurations().clone()
}

/// Returns `configurations` with the project at `project` built as `chosen` in the pair of `configuration` and `platform`.
fn with_selection(configurations: &SolutionConfigurations, project: &Path, pair: (&str, &str), chosen: ProjectSelection) -> SolutionConfigurations {
    let mut mappings = configurations.mappings().clone();
    mappings.entry(project.to_path_buf()).or_default().insert(pair.0, pair.1, chosen);
    SolutionConfigurations::new(configurations.configurations().to_vec(), configurations.platforms().to_vec(), mappings)
}

/// Covers BUILDCONFIG-056: a file that is no valid solution file is refused with the reason, and so nothing is written.
#[test]
fn change_solution_file_when_the_file_is_broken_should_say_why() {
    let cases = [
        ("Demo.slnx", "<Solution><Configurations></Solution>", "it is no valid solution file: "),
        ("Demo.slnx", "<Other />", "it is no valid solution file: there is no <Solution> element."),
        ("Demo.slnx", "<Solution><Project Path=\"a", "it is no valid solution file: "),
        ("Demo.sln", "Project(\"{A}\") = \"App\"\nEndProject\n", "it is no valid solution file: line 1 "),
        ("Demo.txt", "", "it is no valid solution file: its kind is not known."),
        (
            "Demo.sln",
            "Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\nEndGlobal\n",
            "the section SolutionConfigurationPlatforms has no end.",
        ),
    ];
    for (name, text, expected) in cases {
        // Arrange
        let opened = configurations_with(&["Debug"], &["Any CPU"], Vec::new());
        let wanted = configurations_with(&["Debug", "Staging"], &["Any CPU"], Vec::new());

        // Act
        let result = change_solution_file(Path::new(name), text, &opened, &wanted);

        // Assert
        let error = result.expect_err("a broken file is not changed");
        assert!(error.to_string().starts_with(expected), "case: {text}: {error}");
    }
}

/// Covers BUILDCONFIG-056: when the changed text would not say what it is to say, as when a project is in the file twice in a way that the last one decides,
/// the file is refused instead of written.
#[test]
fn change_solution_file_when_the_result_would_not_say_what_is_wanted_should_refuse() {
    // Arrange
    let path = Path::new("Folder").join("Demo.slnx");
    let nested = "<Solution>\n  <Project Path=\"App.csproj\">\n    <Group><BuildType Project=\"Special\" /></Group>\n  </Project>\n</Solution>\n";
    let opened = read_configurations(&path, nested);
    let app = Path::new("Folder").join("App.csproj");
    let wanted = with_selection(&opened, &app, ("Debug", "Any CPU"), selection("Special", "Any CPU", false));
    let wanted = with_selection(&wanted, &app, ("Release", "Any CPU"), selection("Release", "Any CPU", true));

    // Act
    let result = change_solution_file(&path, nested, &opened, &wanted);

    // Assert
    assert_eq!(result, Err(SolutionFileEditError::WouldLose));
}

/// Covers BUILDCONFIG-053 and BUILDCONFIG-055: what another program has changed since the file was read stays: a name, a name that is gone, and a rule.
#[test]
fn change_solution_file_when_another_program_changed_the_file_should_merge_both() {
    // Arrange
    let path = Path::new("Folder").join("Demo.slnx");
    let file = |names: &str, rule: &str| {
        format!("<Solution>\n  <Configurations>\n{names}  </Configurations>\n  <Project Path=\"App.csproj\">\n{rule}  </Project>\n</Solution>\n")
    };
    let name = |name: &str| format!("    <BuildType Name=\"{name}\" />\n");
    let platform = "    <Platform Name=\"Any CPU\" />\n";
    let opened = read_configurations(&path, &file(&[name("Debug").as_str(), &name("Old"), &name("Release"), platform].concat(), ""));
    let wanted = SolutionConfigurations::new(owned(&["Debug", "Old", "Live", "Staging"]), owned(&["Any CPU"]), opened.mappings().clone());
    let rule = "    <BuildType Solution=\"Debug|Any CPU\" Project=\"Nightly\" />\n";
    let pulled = file(&[name("Debug").as_str(), &name("Release"), &name("Nightly"), platform].concat(), rule);

    // Act
    let edited = change_solution_file(&path, &pulled, &opened, &wanted).expect("the file can be changed");

    // Assert
    assert_eq!(edited, file(&[name("Debug").as_str(), &name("Live"), &name("Staging"), &name("Nightly"), platform].concat(), rule));
}

/// Returns the lines of a project's rules, each with white space and quotes of some kind.
fn rule_line() -> impl Strategy<Value = String> {
    let kind = prop::sample::select(vec!["BuildType", "Platform", "Build", "Deploy", "Properties"]);
    let pattern = prop::sample::select(vec!["Debug|x64", "*|x64", "Release|*", "*|*", "Release|Any CPU"]);
    let value = prop::sample::select(vec!["Debug", "x64", "false", "Any CPU"]);
    let layout = prop::sample::select(vec![("\"", " "), ("'", "\n      "), ("\"", "  ")]);
    (kind, pattern, value, layout, prop::sample::select(vec!["/>", " /> <!-- note -->"])).prop_map(|(kind, pattern, value, (quote, space), end)| {
        format!("    <{kind}{space}Project={quote}{value}{quote}{space}Solution = {quote}{pattern}{quote}{end}")
    })
}

/// Returns the text of a `.slnx` file from parts in unusual spellings, with the projects App and Other.
fn slnx_text() -> impl Strategy<Value = String> {
    let rules = prop::collection::vec(rule_line(), 0..4);
    let between = prop::sample::select(vec!["  <!-- <Project Path=\"App.csproj\" /> -->", "  <Folder Name='/Docs/'><File Path=\"a.md\" /></Folder>", ""]);
    let names = prop::sample::select(vec![
        "  <Configurations><BuildType Name='Debug'/><BuildType Name=\"Release\" />\n<Platform Name=\"Any CPU\" /><Platform Name=\"x64\" /></Configurations>",
        "  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <!-- a --><BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>",
    ]);
    let ending = prop::sample::select(vec!["\n", "\r\n"]);
    (prop::sample::select(vec!["", "\u{FEFF}"]), names, between, rules, ending).prop_map(|(mark, names, between, rules, ending)| {
        let project = [vec!["  <Project\n    Path=\"App.csproj\" >".to_owned()], rules, vec!["  </Project>".to_owned()]].concat().join("\n");
        let other = "  <Project Path='Other.csproj'/>";
        // Only some of the lines end differently.
        format!("{mark}<Solution>{ending}{names}\n{between}{ending}{project}\n{other}{ending}</Solution>")
    })
}

/// Returns the text of a `.sln` file from parts in unusual spellings, with the project App.
fn sln_text() -> impl Strategy<Value = String> {
    let rule = prop::sample::select(vec![
        "\t\t{B}.Debug|x64.ActiveCfg=Release|x64",
        "  {b}.Debug|x64.Build.0 = Release|x64",
        "\t\t{B}.Release|Any CPU.ActiveCfg = Release|Any CPU",
        "\t\t{B}.Debug|x64.Deploy.0 = Debug|x64",
        "\t\t# note",
        "",
    ]);
    (prop::collection::vec(rule, 0..6), prop::sample::select(vec!["\n", "\r\n"])).prop_map(|(rules, ending)| {
        let rules: String = rules.into_iter().flat_map(|line| [line, ending]).collect();
        format!(
            "{ending}Project(\"{{A}}\") = \"App\", \"App.csproj\", \"{{B}}\"\nEndProject{ending}Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution{ending}\t\tDebug|x64=Debug|x64\n\t\tRelease|Any CPU = Release|Any CPU{ending}\tEndGlobalSection\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n{rules}\tEndGlobalSection{ending}\tGlobalSection(Other) = preSolution\n\t\tKept = 1\n\tEndGlobalSection\nEndGlobal"
        )
    })
}

proptest! {
    /// Covers BUILDCONFIG-055: writing what was read changes no byte, however the file is written.
    #[test]
    fn change_solution_file_when_nothing_differs_should_change_no_byte(slnx in slnx_text(), sln in sln_text()) {
        for (name, text) in [("Demo.slnx", slnx), ("Demo.sln", sln)] {
            // Arrange
            let path = Path::new("Folder").join(name);
            let configurations = read_configurations(&path, &text);

            // Act
            let changed = change_solution_file(&path, &text, &configurations, &configurations);
            let edited = edit_solution_file(&path, &text, &configurations);

            // Assert
            prop_assert_eq!((changed.as_ref(), edited.as_ref()), (Ok(&text), Ok(&text)));
        }
    }

    /// Covers BUILDCONFIG-055 and BUILDCONFIG-056: when one project is built otherwise in one pair, the file says that afterwards, and every line that is no
    /// rule of the project stays, byte for byte.
    #[test]
    fn change_solution_file_when_one_rule_changes_should_keep_every_other_line(
        slnx in slnx_text(),
        sln in sln_text(),
        own in prop::sample::select(vec!["Debug", "Release", "A \"b\" & <c>"]),
        is_built in any::<bool>(),
    ) {
        for (name, text) in [("Demo.slnx", slnx), ("Demo.sln", sln)] {
            // Arrange
            let path = Path::new("Folder").join(name);
            let app = Path::new("Folder").join("App.csproj");
            let opened = read_configurations(&path, &text);
            let chosen = selection(own, "x64", is_built);
            let wanted = with_selection(&opened, &app, ("Debug", "x64"), chosen.clone());

            // Act
            let edited = change_solution_file(&path, &text, &opened, &wanted).expect("the file can be changed");

            // Assert
            let read = read_configurations(&path, &edited);
            prop_assert_eq!(read.selection_for(&app, "Debug", "x64"), chosen);
            for configuration in ["Debug", "Release"] {
                let pair = (configuration, "Any CPU");
                prop_assert_eq!(read.selection_for(&app, pair.0, pair.1), opened.selection_for(&app, pair.0, pair.1));
            }
            let mut lines = edited.split_inclusive('\n');
            for line in text.split_inclusive('\n').filter(|line| !["<B", "<P", "{B}", "{b}", "Project=", "Solution = "].iter().any(|part| line.contains(part))) {
                prop_assert!(lines.any(|other| other == line), "{:?} is lost: {:?}", line, edited);
            }
        }
    }
}

/// Covers BUILDCONFIG-055 and BUILDCONFIG-056: after a renaming and after a swap everything that a `.sln` file says about a pair is about its new name, with
/// the entries about deploying, and what it says of an unknown project stays.
#[test]
fn change_solution_file_when_names_were_renamed_should_let_deploying_go_with_them() {
    let folder = Path::new("Folder");
    let path = folder.join("Demo.sln");
    let rule = |configuration: &str, own: &str| {
        let key = format!("\t\t{{B}}.{configuration}|Any CPU");
        format!("{key}.ActiveCfg = {own}|Any CPU\n{key}.Build.0 = {own}|Any CPU\n")
    };
    let deploy = |configuration: &str, own: &str| format!("\t\t{{B}}.{configuration}|Any CPU.Deploy.0 = {own}|Any CPU\n");
    let pair = |name: &str| format!("\t\t{name}|Any CPU = {name}|Any CPU\n");
    let other = "\t\t{C}.Release|Any CPU.Deploy.0 = Release|Any CPU\n";
    let text = format!(
        "Project(\"{{A}}\") = \"App\", \"App.csproj\", \"{{B}}\"\nEndProject\nGlobal\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n{}{}\tEndGlobalSection\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n{}{}{}{other}\tEndGlobalSection\nEndGlobal\n",
        pair("Debug"),
        pair("Release"),
        rule("Debug", "Debug"),
        rule("Release", "Release"),
        deploy("Release", "Release"),
    );
    let opened = read_configurations(&path, &text);
    let app = folder.join("App.csproj");
    let to_live: &[(&str, &str)] = &[("Release", "Live")];
    let swapped: &[(&str, &str)] = &[("Debug", "Other"), ("Release", "Debug"), ("Other", "Release")];
    let cases = [("renamed", ["Debug", "Live"], to_live, deploy("Live", "Release")), ("swapped", ["Release", "Debug"], swapped, deploy("Debug", "Release"))];
    for (case, names, changes, expected) in cases {
        // Arrange
        let mut renames = ConfigurationRenames::default();
        for (old, new) in changes {
            renames.configurations.rename(old, new);
        }
        let was = |name: &str| if names.first() == Some(&name) { "Debug" } else { "Release" };
        let pairs = names.iter().map(|name| ((*name).to_owned(), "Any CPU".to_owned(), selection(was(name), "Any CPU", true)));
        let mappings = [(app.clone(), ProjectMapping::new(pairs))].into();
        let wanted = SolutionConfigurations::new(owned(&names), owned(&["Any CPU"]), mappings).with_renames(renames, HashMap::new());

        // Act
        let edited = change_solution_file(&path, &text, &opened, &wanted).expect("the file can be changed");

        // Assert
        assert!(edited.contains(&expected) && edited.contains(other), "case: {case}: {edited}");
        assert_eq!(edited.matches(".Deploy.0").count(), 2, "case: {case}: {edited}");
        let read = read_configurations(&path, &edited);
        for name in names {
            assert_eq!(read.selection_for(&app, name, "Any CPU").configuration, was(name), "case: {case}: {edited}");
        }
    }
}
