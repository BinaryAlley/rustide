//! Unit tests for [`LookIn`].

use serde_json::json;

use crate::look_in::LookIn;

/// Covers FINDFILES-010, FINDFILES-076 and ADR 0004: places and folders are read from the settings file as they were written there, and nothing else is.
#[test]
fn look_in_when_it_is_kept_should_be_read_again() {
    // Arrange
    let folders = if cfg!(windows) { r"C:\One; C:\Two" } else { "/One; /Two" };
    let names = LookIn::PLACES.iter().map(LookIn::name).chain([folders]);

    for name in names {
        // Act
        let read: LookIn = serde_json::from_value(json!(name)).expect("it can be read");

        // Assert
        assert_eq!((read.name(), serde_json::to_value(&read).ok()), (name, Some(json!(name))));
        assert_eq!(read.label() == name, name == folders, "{name}");
    }
    for wrong in [json!("nowhere"), json!(""), json!(3)] {
        assert!(serde_json::from_value::<LookIn>(wrong.clone()).is_err(), "{wrong}");
    }
}

/// Covers FINDFILES-059 and FINDFILES-076: folders can have files that are not open.
#[test]
fn has_closed_files_when_called_should_be_so_for_all_but_documents() {
    // Arrange
    let folder = LookIn::from_argument(if cfg!(windows) { r"C:\One" } else { "/One" }).expect("the path is whole");

    // Act
    let open_only: Vec<LookIn> = LookIn::PLACES.into_iter().chain([folder]).filter(|place| !place.has_closed_files()).collect();

    // Assert
    assert_eq!(open_only, [LookIn::AllOpenDocuments, LookIn::CurrentDocument]);
}
