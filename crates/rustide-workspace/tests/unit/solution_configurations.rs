//! Unit tests for [`SolutionConfigurations`] and its helpers.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    ProjectMapping, ProjectSelection, SolutionConfigurations,
    solution_configurations::{parse_mapped_pair, parse_pair_line, pattern_matches},
};

#[test]
fn new_when_names_are_empty_should_give_the_usual_ones() {
    // Act
    let configurations = SolutionConfigurations::new(Vec::new(), Vec::new(), HashMap::new());

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["Any CPU"]);
    assert_eq!(configurations.default_pair(), ("Debug".to_owned(), "Any CPU".to_owned()));
}

#[test]
fn new_when_names_repeat_ignoring_case_should_keep_the_first_spelling() {
    // Act
    let configurations =
        SolutionConfigurations::new(vec!["Release".to_owned(), "release".to_owned(), " Debug ".to_owned()], vec!["x64".to_owned()], HashMap::new());

    // Assert
    assert_eq!(configurations.configurations(), ["Release", "Debug"]);
    assert_eq!(configurations.platforms(), ["x64"]);
    assert_eq!(configurations.default_pair(), ("Debug".to_owned(), "x64".to_owned()), "Debug exists and Any CPU does not, so the first platform is used");
}

#[test]
fn default_pair_when_neither_usual_name_exists_should_take_the_first_of_each() {
    // Arrange
    let configurations =
        SolutionConfigurations::new(vec!["Staging".to_owned(), "Production".to_owned()], vec!["ARM64".to_owned(), "x86".to_owned()], HashMap::new());

    // Act
    let pair = configurations.default_pair();

    // Assert
    assert_eq!(pair, ("Staging".to_owned(), "ARM64".to_owned()));
}

#[test]
fn configuration_named_when_case_differs_should_return_the_solutions_spelling() {
    // Arrange
    let configurations = SolutionConfigurations::new(vec!["Debug".to_owned()], vec!["Any CPU".to_owned()], HashMap::new());

    // Act
    let found = (configurations.configuration_named("DEBUG"), configurations.platform_named("any cpu"), configurations.configuration_named("Release"));

    // Assert
    assert_eq!(found, (Some("Debug"), Some("Any CPU"), None));
}

#[test]
fn selection_for_when_the_file_maps_the_pair_should_return_the_mapping() {
    // Arrange
    let project = PathBuf::from("/solutions/App/App.csproj");
    let mut mapping = ProjectMapping::default();
    mapping.insert("Release", "Any CPU", ProjectSelection { configuration: "Shipping".to_owned(), platform: "x64".to_owned(), is_built: false });
    let configurations =
        SolutionConfigurations::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["Any CPU".to_owned()], HashMap::from([(project.clone(), mapping)]));

    // Act
    let mapped = configurations.selection_for(&project, "release", "any cpu");
    let unmapped = configurations.selection_for(&project, "Debug", "Any CPU");
    let other_project = configurations.selection_for(Path::new("/solutions/Other/Other.csproj"), "Release", "Any CPU");

    // Assert
    assert_eq!(mapped, ProjectSelection { configuration: "Shipping".to_owned(), platform: "x64".to_owned(), is_built: false });
    assert_eq!(unmapped, ProjectSelection { configuration: "Debug".to_owned(), platform: "Any CPU".to_owned(), is_built: true });
    assert_eq!(other_project, ProjectSelection { configuration: "Release".to_owned(), platform: "Any CPU".to_owned(), is_built: true });
}

#[test]
fn project_mapping_selection_when_pair_is_missing_should_return_none() {
    // Arrange
    let mut mapping = ProjectMapping::new([(
        "Debug".to_owned(),
        "Any CPU".to_owned(),
        ProjectSelection { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned(), is_built: true },
    )]);

    // Act
    let found = mapping.selection("debug", "any cpu").cloned();
    let missing = mapping.selection("Release", "Any CPU").cloned();
    mapping.insert("Release", "Any CPU", ProjectSelection { configuration: "Release".to_owned(), platform: "x64".to_owned(), is_built: true });
    let inserted = mapping.selection("Release", "any cpu").cloned();

    // Assert
    assert_eq!(found.map(|selection| selection.platform), Some("AnyCPU".to_owned()));
    assert_eq!(missing, None);
    assert_eq!(inserted.map(|selection| selection.platform), Some("x64".to_owned()));
}

#[test]
fn pair_parsers_when_lines_are_well_formed_should_return_the_names() {
    // Act
    let pair = parse_pair_line("Debug|Any CPU = Debug|Any CPU");
    let mapped = parse_mapped_pair(" Release | x64 ");
    let bad = (parse_pair_line("no bar here"), parse_pair_line("|Any CPU = |Any CPU"), parse_mapped_pair("Debug"), parse_mapped_pair("Debug|"));

    // Assert
    assert_eq!(pair, Some(("Debug".to_owned(), "Any CPU".to_owned())));
    assert_eq!(mapped, Some(("Release".to_owned(), "x64".to_owned())));
    assert_eq!(bad, (None, None, None, None));
}

#[test]
fn pattern_matches_when_pattern_has_wildcards_should_match_accordingly() {
    // Arrange
    let pair = ("Release".to_owned(), "x64".to_owned());
    let cases = [
        ("no pattern", None, true),
        ("exact", Some("release|X64"), true),
        ("configuration wildcard", Some("*|x64"), true),
        ("platform wildcard", Some("Release|*"), true),
        ("other configuration", Some("Debug|*"), false),
        ("other platform", Some("*|x86"), false),
        ("malformed", Some("Release"), false),
    ];

    for (case, pattern, expected) in cases {
        // Act
        let matched = pattern_matches(pattern, &pair);

        // Assert
        assert_eq!(matched, expected, "case: {case}");
    }
}
