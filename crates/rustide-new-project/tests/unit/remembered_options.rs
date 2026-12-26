//! Unit tests for [`RememberedOptions`].

use std::path::PathBuf;

use rustide_host_protocol::ChosenProjectOption;

use crate::{
    kind_name::KindName,
    remembered_options::RememberedOptions,
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// Returns a project of the kind `console` in `language`, with `framework` and the options called `options`.
fn wanted(language: Option<&str>, framework: Option<&str>, options: &[&str]) -> WantedCreation {
    WantedCreation {
        kind: "console".to_owned(),
        language: language.map(str::to_owned),
        group: None,
        framework: framework.map(str::to_owned),
        name: "River".to_owned(),
        project_folder: PathBuf::from("River"),
        options: options.iter().map(|name| ChosenProjectOption { name: (*name).to_owned(), value: "true".to_owned() }).collect(),
        solution: SolutionPlace::New { name: "River".to_owned(), folder: PathBuf::from("River") },
    }
}

/// Covers NEWPROJ-109: the options belong to the kind and the language, the last ones replace the ones before, and a project without a framework leaves the
/// last framework as it is.
#[test]
fn note_when_projects_are_created_should_keep_the_last_choices() {
    // Arrange
    let mut remembered = RememberedOptions::default();
    let creations = [wanted(Some("C#"), Some("net9.0"), &["Aot", "Https"]), wanted(Some("C#"), None, &["Https"]), wanted(Some("F#"), None, &["Tests"])];

    // Act
    for creation in &creations {
        remembered.note(creation);
    }

    // Assert
    let names = |language: Option<&str>| {
        let name = KindName { kind: "console".to_owned(), language: language.map(str::to_owned), group: None };
        remembered.of(&name).iter().map(|option| option.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(remembered.framework(), Some("net9.0"));
    assert_eq!([Some("C#"), Some("F#"), None].map(names), [vec!["Https".to_owned()], vec!["Tests".to_owned()], Vec::new()]);
}
