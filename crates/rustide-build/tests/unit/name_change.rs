//! Unit tests for creating and renaming configurations and platforms as commands ask for it (BUILDCONFIG-041 to BUILDCONFIG-045, BUILDCONFIG-062).

use std::{collections::HashMap, path::Path};

use rustide_commands::CommandArguments;
use rustide_workspace::SolutionFile;

use crate::{
    configuration_model::ConfigurationModel,
    configuration_service::EditKind,
    name_change::{NameAction, NameChange},
};

/// Returns the model of a solution without projects that has Debug, Release, Any CPU and x64.
fn standard_model() -> ConfigurationModel {
    let lines = "<BuildType Name=\"Debug\" /><BuildType Name=\"Release\" /><Platform Name=\"Any CPU\" /><Platform Name=\"x64\" />";
    let text = format!("<Solution><Configurations>{lines}</Configurations></Solution>");
    let solution = SolutionFile::parse(Path::new("Demo.slnx"), &text).expect("the solution text is valid");
    ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None)
}

/// Returns arguments with `pairs`.
fn arguments(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value))
}

/// Covers BUILDCONFIG-041 and BUILDCONFIG-042: what is left out creates a name without settings, in the solution alone.
#[test]
fn creation_when_only_a_name_is_given_should_create_it_in_the_solution_alone() {
    // Act
    let change = NameChange::creation(EditKind::Platforms, &arguments(&[("name", "ARM64")])).expect("the arguments are complete");

    // Assert
    assert_eq!(change.project, None);
    let NameAction::Create(creation) = change.action else { panic!("it creates a name") };
    assert_eq!((creation.name.as_str(), creation.copy_from, creation.create_in_projects), ("ARM64", None, false));
}

/// Covers the errors of `creation` and `renaming`: what is missing or cannot be read is named.
#[test]
fn creation_and_renaming_when_an_argument_is_missing_or_unreadable_should_say_which() {
    // Arrange
    let kind = EditKind::Configurations;
    let created = |pairs: &[(&str, &str)]| NameChange::creation(kind, &arguments(pairs)).err();
    let renamed = |pairs: &[(&str, &str)]| NameChange::renaming(kind, &arguments(pairs)).err();

    // Act
    let errors =
        [created(&[]), created(&[("name", "Staging"), ("createInProjects", "maybe")]), renamed(&[("name", "Staging")]), renamed(&[("oldName", "Debug")])];

    // Assert
    let words = ["a name", "maybe", "old name", "new name"];
    for (error, word) in errors.iter().zip(words) {
        assert!(error.as_ref().is_some_and(|text| text.contains(word)), "{word}: {error:?}");
    }
}

/// Covers BUILDCONFIG-041 to BUILDCONFIG-045: each kind of change reaches the names of its own kind.
#[test]
fn apply_when_given_each_kind_should_change_the_names_of_that_kind() {
    // Arrange
    let mut model = standard_model();
    let created = |kind, name| NameChange::creation(kind, &arguments(&[("name", name)])).expect("the arguments are complete");
    let renamed = |kind, old, name| NameChange::renaming(kind, &arguments(&[("oldName", old), ("name", name)])).expect("the arguments are complete");
    let changes = [
        created(EditKind::Configurations, "Staging"),
        created(EditKind::Platforms, "ARM64"),
        renamed(EditKind::Configurations, "Release", "Final"),
        renamed(EditKind::Platforms, "x64", "Wide"),
    ];

    // Act
    let results = changes.map(|change| change.apply(&mut model));

    // Assert
    assert_eq!(results, [const { Ok(()) }; 4]);
    let has = |names: &[String], name: &str| names.iter().any(|known| known == name);
    assert!(has(&model.configurations, "Staging") && has(&model.configurations, "Final") && !has(&model.configurations, "Release"), "{model:?}");
    assert!(has(&model.platforms, "ARM64") && has(&model.platforms, "Wide") && !has(&model.platforms, "x64"), "{model:?}");
}

/// Covers the error of `apply`: a name that is taken is not created again.
#[test]
fn apply_when_the_name_exists_should_say_why_it_fails() {
    // Arrange
    let mut model = standard_model();
    let change = NameChange::creation(EditKind::Configurations, &arguments(&[("name", "Debug")])).expect("the arguments are complete");

    // Act
    let result = change.apply(&mut model);

    // Assert
    assert!(result.is_err());
}
