//! Unit tests for the identifiers of documents without a file (RECOVER-042).

use std::path::Component;

use super::*;

/// The name comes from a file that anybody can have written, so it must lead nowhere else.
#[test]
fn new_identifier_when_the_name_is_hostile_should_stay_in_the_folder() {
    // Arrange
    let folder = Path::new("recovery");
    let up = format!("{0}/{0}/Notes.txt", "..");

    for name in ["Notes.txt", "", ".", "..", " ", up.as_str(), "C:\\Windows\\x.cs", "a\u{0}b", "a:stream", "/etc/passwd"] {
        // Act
        let identifiers = [(); 2].map(|()| new_identifier(folder, name));

        // Assert
        for identifier in &identifiers {
            let parts: Vec<Component<'_>> = identifier.components().collect();
            assert!(identifier.starts_with(folder.join(NEW_DOCUMENTS)), "name: {name:?}, identifier: {identifier:?}");
            assert!(parts.len() == 4 && parts.iter().all(|part| matches!(part, Component::Normal(_))), "name: {name:?}, identifier: {identifier:?}");
        }
        assert_ne!(identifiers[0], identifiers[1], "two documents called {name:?} are two");
    }
}

#[test]
fn new_identifier_when_the_name_is_that_of_a_file_should_end_with_it() {
    // Act
    let identifier = new_identifier(Path::new("recovery"), "Notes.cs");

    // Assert
    assert_eq!(identifier.file_name().and_then(|name| name.to_str()), Some("Notes.cs"), "the ending tells the language");
}
