//! Unit tests for [`PathPolicy`].

use std::{fs, path::Path, slice};

use tempfile::TempDir;

use crate::path_policy::{PathPolicy, normalize_lexically};

#[test]
fn allows_when_path_is_an_existing_file_inside_an_allowed_folder_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let file = allowed_folder.path().join("Program.cs");
    fs::write(&file, "class Program {}").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&file, None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_does_not_exist_yet_inside_an_allowed_folder_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&allowed_folder.path().join("new-folder").join("New.cs"), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_is_the_allowed_folder_itself_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(allowed_folder.path(), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_has_dot_segments_that_stay_inside_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(allowed_folder.path().join("source")).expect("a folder can be created in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&allowed_folder.path().join(".").join("source").join("..").join("Program.cs"), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_is_outside_every_allowed_folder_should_return_false() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let other_folder = TempDir::new().expect("a temporary folder can be created");
    let file = other_folder.path().join("secret.txt");
    fs::write(&file, "secret").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&file, None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_is_relative_should_return_false() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(Path::new("Program.cs"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_parent_segments_climb_out_of_the_allowed_folder_should_return_false() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("allowed");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    fs::write(parent_folder.path().join("secret.txt"), "secret").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));
    let cases = [
        ("through an existing folder", allowed_folder.join("..").join("secret.txt")),
        ("through a missing folder", allowed_folder.join("missing").join("..").join("..").join("secret.txt")),
        ("to a missing file", allowed_folder.join("..").join("missing.txt")),
    ];

    for (case, path) in cases {
        // Act
        let is_allowed = policy.allows(&path, None);

        // Assert
        assert!(!is_allowed, "case: {case}");
    }
}

#[test]
fn allows_when_path_is_in_a_sibling_whose_name_starts_with_the_allowed_folder_name_should_return_false() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("project");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    fs::create_dir_all(parent_folder.path().join("project-secrets")).expect("a folder can be created in a temporary folder");
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));

    // Act
    let is_allowed = policy.allows(&parent_folder.path().join("project-secrets").join("key.txt"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_is_inside_the_solution_folder_should_return_true() {
    // Arrange
    let solution_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[]);

    // Act
    let is_allowed = policy.allows(&solution_folder.path().join("App").join("App.csproj"), Some(solution_folder.path()));

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_no_folder_is_allowed_and_no_solution_is_open_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[]);

    // Act
    let is_allowed = policy.allows(&folder.path().join("Program.cs"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_spells_the_allowed_folder_in_another_case_should_follow_the_file_system() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("project");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    let other_spelling = parent_folder.path().join("PROJECT");
    // On a file system that ignores case both spellings name one folder, and the path is inside it; on one that does
    // not, "PROJECT" is a different, missing folder, and the path is outside.
    let is_same_folder = fs::canonicalize(&other_spelling).ok() == fs::canonicalize(&allowed_folder).ok();
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));

    // Act
    let is_allowed = policy.allows(&other_spelling.join("Program.cs"), None);

    // Assert
    assert_eq!(is_allowed, is_same_folder);
}

#[test]
fn normalize_lexically_when_path_has_dot_and_parent_segments_should_remove_them() {
    // Arrange
    let cases = [
        ("current folder", Path::new("/solution/./source"), Path::new("/solution/source")),
        ("parent folder", Path::new("/solution/source/../tests"), Path::new("/solution/tests")),
        ("parent of the root", Path::new("/../solution"), Path::new("/solution")),
        ("nothing to remove", Path::new("/solution/source"), Path::new("/solution/source")),
    ];

    for (case, path, expected) in cases {
        // Act
        let normalized = normalize_lexically(path);

        // Assert
        assert_eq!(normalized, expected, "case: {case}");
    }
}
