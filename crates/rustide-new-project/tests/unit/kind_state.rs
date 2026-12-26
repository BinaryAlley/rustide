//! Unit tests for [`kind_state`], [`frameworks`] and [`newest_framework`].

use rustide_host_protocol::{OfferedProjectKind, ProjectKindEdition, ProjectKindFramework};
use serde_json::json;

use crate::kind_state::{frameworks, kind_state, newest_framework};

/// Frameworks that an edition offers, each as its value and its name.
type Offered = &'static [(&'static str, &'static str)];

/// Returns a kind whose editions, the newest first, have the frameworks `editions`, each as its value and its name.
fn kind(editions: &[&[(&str, &str)]]) -> OfferedProjectKind {
    let framework = |(value, name): &(&str, &str)| ProjectKindFramework { value: (*value).to_owned(), name: (*name).to_owned() };
    OfferedProjectKind {
        group: "River.Library".to_owned(),
        language: None,
        short_names: vec!["library".to_owned(), "lib".to_owned()],
        name: "Library".to_owned(),
        description: None,
        labels: vec!["Common".to_owned()],
        suggested_name: None,
        editions: editions.iter().map(|edition| ProjectKindEdition { frameworks: edition.iter().map(framework).collect(), options: Vec::new() }).collect(),
    }
}

/// Covers NEWPROJ-036: the frameworks of all editions come once each, the oldest first, .NET Standard in front, and what is written otherwise last.
#[test]
fn frameworks_when_several_editions_have_them_should_sort_them_by_age() {
    // Arrange
    let newest: &[(&str, &str)] = &[("net11.0", ".NET 11.0"), ("net9.0", "newest name"), ("wild", "Wild"), ("net48", ".NET Framework 4.8"), ("early", "Early")];
    let oldest: &[(&str, &str)] =
        &[("net9.0", "old name"), ("netcoreapp3.1", ".NET Core 3.1"), ("net10.0-windows", ".NET 10.0"), ("netstandard2.1", "2.1"), ("netstandard2.0", "2.0")];
    let offered = kind(&[newest, oldest]);

    // Act
    let sorted = frameworks(&offered);

    // Assert
    let values: Vec<&str> = sorted.iter().map(|framework| framework.value.as_str()).collect();
    assert_eq!(values, ["netstandard2.0", "netstandard2.1", "net48", "netcoreapp3.1", "net9.0", "net10.0-windows", "net11.0", "wild", "early"]);
    assert_eq!(sorted.iter().find(|framework| framework.value == "net9.0").map(|framework| framework.name.as_str()), Some("newest name"));
}

/// Covers NEWPROJ-036: the newest framework is the one with the highest version, and one that is written otherwise counts only when there is no other.
#[test]
fn newest_framework_when_some_are_written_otherwise_should_prefer_a_known_one() {
    // Arrange
    let cases: [(Offered, Option<&str>); 3] =
        [(&[("wild", "Wild"), ("net9.0", "9"), ("net11.0", "11")], Some("net11.0")), (&[("wild", "Wild")], Some("wild")), (&[], None)];
    for (offered, expected) in cases {
        // Act
        let kind = kind(&[offered]);
        let newest = newest_framework(&kind);

        // Assert
        assert_eq!(newest.map(|framework| framework.value.as_str()), expected, "case: {offered:?}");
    }
}

/// Covers NEWPROJ-092: a kind says everything but its group, and its editions only when it was asked for by name.
#[test]
fn kind_state_when_editions_are_wanted_should_have_them_and_never_the_group() {
    // Arrange
    let offered = kind(&[&[("net11.0", ".NET 11.0")]]);

    // Act
    let [short, long] = [false, true].map(|has_editions| kind_state(&offered, has_editions));

    // Assert
    assert_eq!(
        short,
        json!({
            "kind": "library", "shortNames": ["library", "lib"], "language": null, "name": "Library", "description": null, "labels": ["Common"],
            "suggestedName": null, "frameworks": [{ "value": "net11.0", "name": ".NET 11.0" }],
        })
    );
    assert_eq!(long["editions"][0]["frameworks"], short["frameworks"]);
    assert!(!long.to_string().contains("River.Library"), "the group is the host's: {long}");
}
