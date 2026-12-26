//! Unit tests for [`RememberedPlaces`].

use std::{env, path::Path};

use rustide_commands::CommandArguments;
use rustide_platform::is_same_path;

use super::LOCATION_COUNT;
use crate::{remembered_places::RememberedPlaces, wanted_creation::WantedCreation};

/// Returns what creates `River` in the folder `location` below the folder for temporary files.
fn wanted(location: &str, is_same_directory: bool, open: Option<&Path>) -> Result<WantedCreation, String> {
    let place = env::temp_dir().join(location).to_string_lossy().into_owned();
    let named = CommandArguments::default().with("kind", "console").with("name", "River").with("location", place);
    WantedCreation::of(&named.with("sameDirectory", if is_same_directory { "true" } else { "false" }), open)
}

#[test]
fn note_when_a_location_is_used_again_should_move_it_to_the_front() {
    // Arrange
    let mut places = RememberedPlaces::default();
    let used = ["one", "two", "one"].map(|location| wanted(location, location == "two", None).expect("the place can be used"));

    // Act
    for creation in &used {
        places.note(creation);
    }

    // Assert
    assert_eq!(places.locations(), ["one", "two"].map(|location| env::temp_dir().join(location).to_string_lossy().into_owned()));
    assert!(!places.is_same_directory());
}

#[test]
fn note_when_many_locations_are_used_should_keep_the_last_ones() {
    // Arrange
    let mut places = RememberedPlaces::default();

    // Act
    for number in 0..=LOCATION_COUNT {
        places.note(&wanted(&format!("place{number}"), true, None).expect("the place can be used"));
    }

    // Assert
    assert_eq!(places.locations().len(), LOCATION_COUNT);
    assert!(places.locations().first().is_some_and(|location| location.ends_with(&LOCATION_COUNT.to_string())), "{places:?}");
    assert!(places.is_same_directory());
}

#[test]
fn note_when_the_project_goes_into_an_open_solution_should_remember_nothing() {
    // Arrange
    let mut places = RememberedPlaces::default();
    let solution = env::temp_dir().join("Water.slnx");

    // Act
    places.note(&wanted("one", false, Some(&solution)).expect("the place can be used"));

    // Assert
    assert_eq!(places.locations(), [""; 0]);
}

/// Covers NEWPROJ-113: a location that is written in another letter case stands in the list once where the file system takes both for the same.
#[test]
fn note_when_a_location_is_spelled_differently_should_compare_as_the_file_system_does() {
    // Arrange
    let mut places = RememberedPlaces::default();
    let [first, second] = ["shop", "SHOP"].map(|location| wanted(location, false, None).expect("the place can be used"));
    let [one, other] = ["shop", "SHOP"].map(|location| env::temp_dir().join(location));

    // Act
    places.note(&first);
    places.note(&second);

    // Assert
    assert_eq!(places.locations().len(), if is_same_path(&one, &other) { 1 } else { 2 });
    assert_eq!(places.locations().first().map(String::as_str), other.to_str());
}
