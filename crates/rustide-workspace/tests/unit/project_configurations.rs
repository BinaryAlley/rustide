//! Unit tests for [`ProjectConfigurations`].

use std::fs;

use crate::ProjectConfigurations;

#[test]
fn parse_when_properties_name_configurations_and_platforms_should_read_them_in_order() {
    // Arrange
    let text = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <Configurations>Debug;Release;Staging</Configurations>
    <Platforms>AnyCPU;x64</Platforms>
  </PropertyGroup>
</Project>"#;

    // Act
    let configurations = ProjectConfigurations::parse(text).expect("the project text is valid");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release", "Staging"]);
    assert_eq!(configurations.platforms(), ["AnyCPU", "x64"]);
}

#[test]
fn parse_when_nothing_names_configurations_should_use_the_defaults() {
    // Arrange
    let text = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType></PropertyGroup></Project>"#;

    // Act
    let configurations = ProjectConfigurations::parse(text).expect("the project text is valid");

    // Assert
    assert_eq!(configurations, ProjectConfigurations::default());
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["AnyCPU"]);
}

#[test]
fn parse_when_property_groups_are_conditioned_should_gather_their_pairs() {
    // Arrange
    let text = r#"<Project>
  <PropertyGroup Condition=" '$(Configuration)|$(Platform)' == 'Debug|AnyCPU' "><OutputPath>bin\Debug\</OutputPath></PropertyGroup>
  <PropertyGroup Condition="'$(Configuration)|$(Platform)'=='Release|x64'"><OutputPath>bin\x64\</OutputPath></PropertyGroup>
  <PropertyGroup Condition="'$(Configuration)|$(Platform)'=='Debug|x64'" />
</Project>"#;

    // Act
    let configurations = ProjectConfigurations::parse(text).expect("the project text is valid");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["AnyCPU", "x64"]);
}

/// Covers PROJPROP-033: a value for one configuration alone takes the other one away from neither the page nor a build.
#[test]
fn parse_when_only_conditions_name_configurations_should_keep_the_usual_ones() {
    for (named, expected) in [("Release", &["Debug", "Release"][..]), ("Staging", &["Debug", "Release", "Staging"])] {
        // Arrange
        let text = format!("<Project><PropertyGroup Condition=\"'$(Configuration)|$(Platform)'=='{named}|AnyCPU'\" /></Project>");

        // Act
        let configurations = ProjectConfigurations::parse(&text).expect("the project text is valid");

        // Assert
        assert_eq!(configurations.configurations(), expected, "{named}");
        assert_eq!(configurations.platforms(), ["AnyCPU"], "{named}");
    }
}

#[test]
fn parse_when_text_is_not_xml_should_return_an_error() {
    // Act
    let result = ProjectConfigurations::parse("<Project><PropertyGroup></Project>");

    // Assert
    assert!(result.is_err(), "unexpected result: {result:?}");
}

#[test]
fn read_when_file_is_missing_should_return_the_defaults() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let configurations = ProjectConfigurations::read(&folder.path().join("Missing.csproj"));

    // Assert
    assert_eq!(configurations, ProjectConfigurations::default());
}

#[test]
fn read_when_file_names_a_configuration_should_read_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("App.csproj");
    fs::write(&path, "<Project><PropertyGroup><Configurations>Debug;Staging</Configurations></PropertyGroup></Project>").expect("the project can be written");

    // Act
    let configurations = ProjectConfigurations::read(&path);

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Staging"]);
}

/// Covers BUILDCONFIG-023: "Any CPU" of a solution is the platform `AnyCPU` of a project, also when the project lists another one first.
#[test]
fn resolve_when_the_solution_says_any_cpu_should_find_the_platform_that_projects_call_otherwise() {
    // Arrange
    let configurations = ProjectConfigurations::new(vec!["Debug".to_owned()], vec!["x64".to_owned(), "AnyCPU".to_owned()]);

    // Act
    let resolved = configurations.resolve("Debug", "Any CPU");

    // Assert
    assert_eq!(resolved, ("Debug".to_owned(), "AnyCPU".to_owned()));
}

#[test]
fn resolve_when_pair_is_missing_should_fall_back_to_matching_configuration_then_first() {
    // Arrange
    let configurations = ProjectConfigurations::parse(
        "<Project><PropertyGroup><Configurations>Debug;Release</Configurations><Platforms>AnyCPU;x64</Platforms></PropertyGroup></Project>",
    )
    .expect("the project text is valid");
    let cases = [
        ("exact", "debug", "ANYCPU", ("Debug", "AnyCPU")),
        ("configuration matches, platform does not", "Release", "ARM", ("Release", "AnyCPU")),
        ("neither matches", "Staging", "ARM", ("Debug", "AnyCPU")),
    ];

    for (case, configuration, platform, expected) in cases {
        // Act
        let resolved = configurations.resolve(configuration, platform);

        // Assert
        assert_eq!(resolved, (expected.0.to_owned(), expected.1.to_owned()), "case: {case}");
    }
}
