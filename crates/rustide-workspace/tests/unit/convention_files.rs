//! Unit tests for [`ConventionFiles`].

use std::{fs, path::Path};

use tempfile::TempDir;

use crate::ConventionFiles;

/// Returns a folder whose `.editorconfig` files, each named by its folder, hold the texts given.
fn folder_with(files: &[(&str, &[u8])]) -> TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    for (place, text) in files {
        let inner = folder.path().join(place);
        fs::create_dir_all(&inner).expect("the folder can be created");
        fs::write(inner.join(".editorconfig"), text).expect("the file can be written");
    }
    folder
}

/// Returns the indent size and the tab size for the file `name` in `folder`.
fn sizes(folder: &TempDir, name: &str) -> (Option<usize>, Option<usize>) {
    let conventions = ConventionFiles::conventions_of(&folder.path().join(name));
    (conventions.indent_size(), conventions.tab_size())
}

/// Covers CONVENTION-010, CONVENTION-011 and CONVENTION-021: each file is matched from its own folder, and the nearer one goes first, pair by pair.
#[test]
fn conventions_of_when_files_lie_above_one_another_should_let_the_nearer_one_win() {
    // Arrange
    let folder = folder_with(&[
        ("", b"root = true\n[*]\nindent_size = 1\ntab_width = 1\n[a/b/*.cs]\ntab_width = 6\n"),
        ("a", b"[b/*.cs]\nindent_size = 3\n"),
        ("a/b", b"[*.md]\nindent_size = 5\n"),
    ]);

    // Act
    let found = ["a/b/c.cs", "a/b/c.md", "a/c.cs"].map(|name| sizes(&folder, name));

    // Assert
    assert_eq!(found, [(Some(3), Some(6)), (Some(5), Some(1)), (Some(1), Some(1))]);
}

/// Covers CONVENTION-010.
#[test]
fn conventions_of_when_a_file_is_the_root_should_not_look_above_it() {
    // Arrange
    let folder = folder_with(&[("", b"root = true\n[*]\ntab_width = 1\n"), ("a", b"root = true\n[*]\nindent_size = 3\n")]);

    // Act
    let found = sizes(&folder, "a/c.cs");

    // Assert
    assert_eq!(found, (Some(3), Some(3)));
}

/// Covers CONVENTION-070: a folder of that name and a file that is too large are as if they were not there, and the search goes on.
#[test]
fn conventions_of_when_a_file_cannot_be_used_should_go_on_above_it() {
    // Arrange
    let mut large = b"root = true\n[*]\nindent_size = 3\n".to_vec();
    large.resize(1024 * 1024 + 1, b'\n');
    let folder = folder_with(&[("", b"root = true\n[*]\nindent_size = 2\n"), ("a", &large), ("b", b"")]);
    fs::create_dir_all(folder.path().join("c/.editorconfig")).expect("the folder can be created");

    // Act
    let found = ["a/c.cs", "c/c.cs"].map(|name| sizes(&folder, name).0);

    // Assert
    assert_eq!(found, [Some(2), Some(2)]);
}

/// Covers CONVENTION-070: exactly the largest size counts.
#[test]
fn conventions_of_when_a_file_is_as_large_as_allowed_should_use_it() {
    // Arrange
    let mut large = b"root = true\n[*]\nindent_size = 3\n".to_vec();
    large.resize(1024 * 1024, b'\n');
    let folder = folder_with(&[("", &large)]);

    // Act
    let found = sizes(&folder, "c.cs").0;

    // Assert
    assert_eq!(found, Some(3));
}

/// Covers CONVENTION-060.
#[test]
fn is_one_when_the_name_differs_should_know_the_convention_files() {
    let cases = [("a/.editorconfig", true), (".editorconfig", true), ("a/.editorconfig/b", false), ("a/x.editorconfig", false), ("", false)];
    for (path, expected) in cases {
        // Act
        let is_one = ConventionFiles::is_one(Path::new(path));

        // Assert
        assert_eq!(is_one, expected, "{path}");
    }
}
