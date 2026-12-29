//! Unit tests for the texts that the commands make. What they do is tested in `tests/integration`.

use std::path::MAIN_SEPARATOR;

use super::*;

/// Covers PROJPROP-020: a chosen file or folder is written from the folder of the project on.
#[test]
fn relative_path_when_a_path_is_below_the_project_should_begin_there() {
    // Arrange
    let folder = Path::new("River.Gate");

    // Act
    let paths = [
        relative_path(folder, &folder.join("gate.ico"), BrowsedKind::File),
        relative_path(folder, &folder.join("out"), BrowsedKind::Folder),
        relative_path(folder, Path::new("elsewhere"), BrowsedKind::Folder),
    ];

    // Assert
    assert_eq!(paths, ["gate.ico".to_owned(), format!("out{MAIN_SEPARATOR}"), format!("elsewhere{MAIN_SEPARATOR}")]);
}
