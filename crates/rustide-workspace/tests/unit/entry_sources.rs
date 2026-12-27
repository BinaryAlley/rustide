//! Unit tests for [`EntrySources`].

use crate::EntrySources;

/// Covers DIAG-055: the rows of the box, and that both sources are shown until somebody chooses.
#[test]
fn from_name_when_given_the_name_of_each_should_return_it() {
    // Arrange
    let names = ["Build + Live Analysis", "Build Only", "Live Analysis Only"];

    // Act
    let found = names.map(EntrySources::from_name);

    // Assert
    assert_eq!(found, EntrySources::ALL.map(Some));
    assert_eq!(EntrySources::default().name(), "Build + Live Analysis");
}

#[test]
fn from_name_when_nothing_is_called_so_should_return_none() {
    for name in ["", "build only", "Live Analysis"] {
        // Act
        let found = EntrySources::from_name(name);

        // Assert
        assert_eq!(found, None, "name: {name}");
    }
}
