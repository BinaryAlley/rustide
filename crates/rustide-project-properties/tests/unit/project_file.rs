//! Unit tests for [`ProjectFile`].

use std::path::Path;

use super::*;

/// A project file with a value for all, one for a configuration, and one with a condition that only MSBuild can tell.
const TEXT: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <Optimize>false</Optimize>
  </PropertyGroup>
  <PropertyGroup Condition="'$(Configuration)|$(Platform)'=='Debug|AnyCPU'">
    <Optimize>true</Optimize>
  </PropertyGroup>
  <PropertyGroup>
    <Nullable Condition="'$(CI)'=='true'">disable</Nullable>
  </PropertyGroup>
  <Target Name="PreBuild" BeforeTargets="PreBuildEvent">
    <Exec Command="echo before" />
  </Target>
</Project>
"#;

/// Returns the pair of `configuration` and `AnyCPU`.
fn pair(configuration: &str) -> ConfigurationPair {
    ConfigurationPair { configuration: configuration.to_owned(), platform: "AnyCPU".to_owned() }
}

/// Returns the project file with `text`.
fn file(text: &str) -> ProjectFile {
    ProjectFile::read(Path::new("River.Gate.csproj"), text).expect("the text is a project")
}

/// Covers PROJPROP-021 and PROJPROP-033.
#[test]
fn value_when_a_configuration_has_its_own_should_prefer_the_last_entry_that_counts() {
    // Arrange
    let file = file(TEXT);

    // Act
    let values = [file.value("Optimize", &pair("Debug")), file.value("Optimize", &pair("release")), file.value("Nullable", &pair("Debug"))];

    // Assert
    assert_eq!(values, [Some("true"), Some("false"), None]);
    assert!(file.has_own_entry("Optimize", &pair("debug")) && !file.has_own_entry("Optimize", &pair("Release")));
}

/// Covers PROJPROP-036.
#[test]
fn other_condition_when_an_entry_has_one_should_return_it() {
    // Arrange
    let file = file(TEXT);

    // Act
    let conditions = [file.other_condition("Nullable"), file.other_condition("Optimize"), file.other_condition("NoWarn")];

    // Assert
    assert_eq!(conditions, [Some("'$(CI)'=='true'"), None, None]);
}

/// Covers PROJPROP-024: a project that names no configurations has those that every project has.
#[test]
fn pairs_when_nothing_is_named_should_have_debug_first() {
    // Act
    let pairs = file("<Project />").pairs();

    // Assert
    assert_eq!(pairs, [pair("Debug"), pair("Release")]);
}

/// Covers PROJPROP-041.
#[test]
fn event_when_a_target_runs_commands_should_return_them() {
    // Arrange
    let file = file(TEXT);

    // Act
    let events = [file.event(BuildEvent::Before), file.event(BuildEvent::After)];

    // Assert
    assert_eq!(events, [&BuildEventEntry::Commands("echo before".to_owned()), &BuildEventEntry::Missing]);
}

/// Covers the edge case of a broken project file.
#[test]
fn read_when_the_text_is_no_project_should_say_so() {
    // Act
    let failures = ["", "<Project>", "<Solution />", "not xml"].map(|text| ProjectFile::read(Path::new("River.Gate.csproj"), text).err());

    // Assert
    assert!(failures.iter().all(|failure| failure.as_ref().is_some_and(|reason| !reason.is_empty())), "{failures:?}");
}

/// Covers PROJPROP-041: MSBuild is asked once for each property.
#[test]
fn property_names_when_called_should_name_each_once() {
    // Act
    let names = property_names();

    // Assert
    assert!(names.is_sorted_by(|first, second| first < second), "{names:?}");
    assert!(names.contains(&SEVERAL_FRAMEWORKS) && names.contains(&"TargetFramework") && !names.contains(&"PreBuildEvent"));
}
