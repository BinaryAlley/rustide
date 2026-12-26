//! Unit tests for letting deployment go with renamed configurations and platforms.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    ConfigurationRenames, ProjectMapping, SolutionConfigurations, SolutionFileEditError,
    deployment_rules::{rename_sln_deployment, rename_slnx_deployment},
};

/// Returns the renamings `configurations` and `platforms`.
fn renames(configurations: &[(&str, &str)], platforms: &[(&str, &str)]) -> ConfigurationRenames {
    let mut renames = ConfigurationRenames::default();
    for (old, new) in configurations {
        renames.configurations.rename(old, new);
    }
    for (old, new) in platforms {
        renames.platforms.rename(old, new);
    }
    renames
}

/// Returns configurations that map the project App in `folder`, with the renamings `solution` of the solution and `project` of App.
fn wanted(folder: &Path, solution: ConfigurationRenames, project: ConfigurationRenames) -> SolutionConfigurations {
    let app = folder.join("App.csproj");
    let mappings: HashMap<PathBuf, ProjectMapping> = [(app.clone(), ProjectMapping::default())].into();
    SolutionConfigurations::new(Vec::new(), Vec::new(), mappings).with_renames(solution, [(app, project)].into())
}

/// Returns a `.sln` file with the projects App, `{a}`, and Other, `{b}`, and the lines `rules` about them.
fn sln(rules: &str) -> String {
    let projects = "Project(\"{T}\") = \"App\", \"App.csproj\", \"{a}\"\r\nEndProject\nProject(\"{T}\") = \"Other\", \"Other.csproj\", \"{b}\"\nEndProject\n";
    format!("{projects}Global\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n{rules}\tEndGlobalSection\nEndGlobal\n")
}

/// Covers BUILDCONFIG-055: in a `.sln` file both sides of an entry about deploying are renamed, whatever its spaces and letter case, and nothing else is.
#[test]
fn rename_sln_deployment_when_names_were_renamed_should_change_only_the_entries_of_the_mapped_projects() {
    // Arrange
    let folder = Path::new("Folder");
    let solution = renames(&[("Release", "Live"), ("Debug", "Release"), ("Live", "Debug")], &[]);
    let project = renames(&[("Release", "Shipping")], &[("AnyCPU", "ARM64")]);
    let before = sln(concat!(
        "\t\t{A}.Release|Any CPU.ActiveCfg = Release|Any CPU\r\n",
        "\t\t{A}.release|Any CPU.Deploy.0=Release|Any CPU \r\n",
        "\t\t{a}.Debug|x64.Deploy.0 = Release|x64\n",
        "\t\t{a}.Debug|x64.Other.0 = Release|x64\n",
        "\t\t# {a}.Debug|x64.Deploy.0 = Release|x64\n",
        "\t\t{b}.Debug|x64.Deploy.0 = Release|x64\n",
    ));

    // Act
    let after = rename_sln_deployment(folder, &before, &wanted(folder, solution, project));

    // Assert
    let expected = before
        .replace("{A}.release|Any CPU.Deploy.0=Release|Any CPU \r\n", "{A}.Debug|Any CPU.Deploy.0=Shipping|ARM64 \r\n")
        .replace("\t\t{a}.Debug|x64.Deploy.0 = Release|x64", "\t\t{a}.Release|x64.Deploy.0 = Shipping|x64");
    assert_eq!(after.as_deref(), Ok(expected.as_str()));
}

/// Covers BUILDCONFIG-055: a platform of a project that is called Any CPU afterwards is written as solution files write it.
#[test]
fn rename_sln_deployment_when_a_platform_becomes_any_cpu_should_write_it_as_solutions_do() {
    // Arrange
    let folder = Path::new("Folder");
    let before = sln("\t\t{a}.Debug|x64.Deploy.0 = Debug|x64\n");
    let project = renames(&[], &[("x64", "AnyCPU")]);

    // Act
    let after = rename_sln_deployment(folder, &before, &wanted(folder, ConfigurationRenames::default(), project));

    // Assert
    assert_eq!(after.as_deref(), Ok(before.replace("= Debug|x64", "= Debug|Any CPU").as_str()));
}

/// Covers BUILDCONFIG-056: a section without an end is refused.
#[test]
fn rename_sln_deployment_when_the_section_has_no_end_should_say_so() {
    // Arrange
    let folder = Path::new("Folder");
    let text = sln("").replace("\tEndGlobalSection\n", "");

    // Act
    let result = rename_sln_deployment(folder, &text, &wanted(folder, renames(&[("Debug", "Dev")], &[]), ConfigurationRenames::default()));

    // Assert
    assert!(matches!(result, Err(SolutionFileEditError::SectionWithoutEnd { .. })), "unexpected result: {result:?}");
}

/// Covers BUILDCONFIG-055: in a `.slnx` file the pairs that a rule about deploying is for are renamed, in both kinds of quotes and with patterns, and nothing
/// else is.
#[test]
fn rename_slnx_deployment_when_names_were_renamed_should_change_only_the_rules_of_the_mapped_projects() {
    // Arrange
    let folder = Path::new("Folder");
    let solution = renames(&[("Release", "A&B's")], &[("x64", "AMD64")]);
    let project = renames(&[("Release", "Shipping")], &[]);
    let file = |first: &str, second: &str, third: &str| {
        format!(
            "<Solution>\r\n  <!-- <Deploy Solution=\"Release|*\" /> -->\n  <Project Path=\"App.csproj\">\n    <Build Solution=\"Release|*\" />\n    <Deploy\n Solution={first}/><Deploy Solution={second} Project=\"false\" />\n    <Deploy /><Deploy Solution={third} />\n  </Project>\n  <Project Path=\"Other.csproj\"><Deploy Solution=\"Release|*\" /></Project>\n</Solution>"
        )
    };
    let before = file("'release|*'", "\"* | x64\"", "\"Debug|*\"");

    // Act
    let after = rename_slnx_deployment(folder, &before, &wanted(folder, solution, project));

    // Assert
    assert_eq!(after.as_deref(), Ok(file("'A&amp;B&apos;s|*'", "\"* | AMD64\"", "\"Debug|*\"").as_str()));
}

/// Covers BUILDCONFIG-055: without a renaming no byte differs.
#[test]
fn rename_deployment_when_nothing_was_renamed_should_change_no_byte() {
    // Arrange
    let folder = Path::new("Folder");
    let none = wanted(folder, ConfigurationRenames::default(), ConfigurationRenames::default());
    let sln = sln("\t\t{a}.Debug|x64.Deploy.0 = Debug|x64\n");
    let slnx = "<Solution><Project Path=\"App.csproj\"><Deploy Solution='Debug|*'/></Project></Solution>";

    // Act
    let after = (rename_sln_deployment(folder, &sln, &none), rename_slnx_deployment(folder, slnx, &none));

    // Assert
    assert_eq!((after.0.as_deref(), after.1.as_deref()), (Ok(sln.as_str()), Ok(slnx)));
}
