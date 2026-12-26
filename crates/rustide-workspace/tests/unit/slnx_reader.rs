//! Unit tests for the `.slnx` reader.

use std::path::Path;

use crate::{
    SolutionEntry,
    slnx_reader::{read_slnx, read_slnx_with_configurations},
    solution_file::resolve_path,
};

#[test]
fn read_slnx_when_folders_hold_projects_and_files_should_nest_them() {
    // Arrange
    let folder = Path::new("/solutions");
    let text = r#"<Solution>
  <Folder Name="/build/" />
  <Folder Name="/src/">
    <Project Path="src/Sample.App/Sample.App.csproj" />
  </Folder>
  <Folder Name="/src/tools/">
    <File Path="tools/readme.md" />
  </Folder>
  <Project Path="Sample.Library/Sample.Library.csproj" Type="Classic C#" />
</Solution>"#;

    // Act
    let result = read_slnx(folder, text);

    // Assert
    let expected = vec![
        SolutionEntry::Folder { name: "build".to_owned(), entries: Vec::new() },
        SolutionEntry::Folder {
            name: "src".to_owned(),
            entries: vec![
                SolutionEntry::Project { name: "Sample.App".to_owned(), path: resolve_path(folder, "src/Sample.App/Sample.App.csproj") },
                SolutionEntry::Folder { name: "tools".to_owned(), entries: vec![SolutionEntry::File { path: resolve_path(folder, "tools/readme.md") }] },
            ],
        },
        SolutionEntry::Project { name: "Sample.Library".to_owned(), path: resolve_path(folder, "Sample.Library/Sample.Library.csproj") },
    ];
    assert_eq!(result, Ok(expected));
}

#[test]
fn read_slnx_when_attribute_has_escapes_should_unescape_them() {
    // Act
    let result = read_slnx(Path::new(""), r#"<Solution><Project Path="R&amp;D/Lab.csproj" /></Solution>"#);

    // Assert
    assert_eq!(result, Ok(vec![SolutionEntry::Project { name: "Lab".to_owned(), path: resolve_path(Path::new(""), "R&D/Lab.csproj") }]));
}

#[test]
fn read_slnx_when_element_has_no_path_should_skip_it() {
    // Act
    let result = read_slnx(Path::new(""), "<Solution><Project /><File /><Properties /></Solution>");

    // Assert
    assert_eq!(result, Ok(Vec::new()));
}

#[test]
fn read_slnx_when_text_is_not_a_solution_should_fail() {
    // Arrange
    let cases = [
        ("no Solution element", "<Other />"),
        ("empty", ""),
        ("malformed attribute", "<Solution><Project Path=unquoted /></Solution>"),
        ("mismatched end", "<Solution></Folder>"),
    ];

    for (case, text) in cases {
        // Act
        let result = read_slnx(Path::new(""), text);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn read_slnx_when_solution_element_is_self_closing_should_return_no_entries() {
    // Act
    let result = read_slnx(Path::new(""), "<Solution />");

    // Assert
    assert_eq!(result, Ok(Vec::new()));
}

/// Covers BUILDCONFIG-020 and BUILDCONFIG-023: `.slnx` names its configurations and maps projects through child elements.
#[test]
fn read_slnx_with_configurations_when_projects_have_rules_should_map_each_pair() {
    // Arrange
    let folder = Path::new("/solutions");
    let text = r#"<Solution>
  <Configurations><BuildType Name="Debug" /><BuildType Name="Release" /><Platform Name="Any CPU" /><Platform Name="x64" /></Configurations>
  <Project Path="App/App.csproj"><Platform Project="x64" /></Project>
  <Project Path="Core/Core.csproj"><BuildType Solution="Release|*" Project="Shipping" /><Build Type="x" /><Platform Project="x64" /></Project>
  <Project Path="Left/Left.csproj"><Build Project="false" /></Project>
</Solution>"#;

    // Act
    let (_, configurations) = read_slnx_with_configurations(folder, text).expect("the text is valid");
    let app_release = configurations.selection_for(&resolve_path(folder, "App/App.csproj"), "Release", "x64");
    let core_release = configurations.selection_for(&resolve_path(folder, "Core/Core.csproj"), "Release", "Any CPU");
    let core_debug = configurations.selection_for(&resolve_path(folder, "Core/Core.csproj"), "Debug", "x64");
    let left = configurations.selection_for(&resolve_path(folder, "Left/Left.csproj"), "Debug", "Any CPU");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["Any CPU", "x64"]);
    assert_eq!((app_release.configuration.as_str(), app_release.platform.as_str(), app_release.is_built), ("Release", "x64", true));
    assert_eq!((core_release.configuration.as_str(), core_release.platform.as_str(), core_release.is_built), ("Shipping", "x64", true));
    assert_eq!((core_debug.configuration.as_str(), core_debug.platform.as_str()), ("Debug", "x64"));
    assert!(!left.is_built);
}

/// Covers BUILDCONFIG-020: without a Configurations element the usual names apply.
#[test]
fn read_slnx_with_configurations_when_there_is_no_configurations_element_should_give_the_defaults() {
    // Arrange
    let text = r#"<Solution><Project Path="App/App.csproj"><Platform Project="x64" /></Project></Solution>"#;

    // Act
    let (_, configurations) = read_slnx_with_configurations(Path::new("/s"), text).expect("the text is valid");
    let selection = configurations.selection_for(Path::new("/s/App/App.csproj"), "Debug", "Any CPU");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["Any CPU"]);
    assert_eq!((selection.is_built, selection.platform.as_str()), (true, "x64"));
}

/// Covers BUILDCONFIG-020 and BUILDCONFIG-055: a file that names its configurations but no platform has the usual platform, and its rules count for the pairs
/// that the solution has.
#[test]
fn read_slnx_with_configurations_when_no_platform_is_named_should_apply_rules_to_the_named_configurations() {
    // Arrange
    let text =
        "<Solution><Configurations><BuildType Name=\"Live\" /></Configurations><Project Path=\"App.csproj\"><Build Project=\"false\" /></Project></Solution>";
    let folder = Path::new("Folder");

    // Act
    let (_, configurations) = read_slnx_with_configurations(folder, text).expect("the solution can be read");

    // Assert
    assert_eq!((configurations.configurations(), configurations.platforms()), (&["Live".to_owned()][..], &["Any CPU".to_owned()][..]));
    assert!(!configurations.selection_for(&folder.join("App.csproj"), "Live", "Any CPU").is_built);
}
