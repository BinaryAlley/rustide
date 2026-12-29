//! Integration tests for [`rename_without_replacing`] and [`is_name_taken`] (specs/editor/rename.md, RENAME-037).

use std::{fs, io::ErrorKind, path::Path};

use rustide_platform::{is_name_taken, rename_without_replacing};
use tempfile::TempDir;

/// Returns the names in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// Covers RENAME-037: the file has the new name and its content, and the old name is free.
#[test]
fn rename_without_replacing_when_the_name_is_free_should_give_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let (from, to) = (folder.path().join("Basket.cs"), folder.path().join("Hamper.cs"));
    fs::write(&from, "class Basket;").expect("the file can be written");

    // Act
    let result = rename_without_replacing(&from, &to);

    // Assert
    assert!(result.is_ok(), "unexpected result: {result:?}");
    assert_eq!(names_in(folder.path()), ["Hamper.cs"]);
    assert_eq!(fs::read_to_string(&to).ok().as_deref(), Some("class Basket;"));
}

/// Covers RENAME-037 and FILEOP-074: neither a file nor a folder is ever replaced, not even an empty one.
#[test]
fn rename_without_replacing_when_the_name_is_taken_should_change_nothing() {
    for is_folder in [false, true] {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be made");
        let (from, to) = (folder.path().join("Basket.cs"), folder.path().join("Hamper.cs"));
        fs::write(&from, "basket").expect("the file can be written");
        if is_folder { fs::create_dir_all(&to) } else { fs::write(&to, "") }.expect("the other entry can be made");

        // Act
        let result = rename_without_replacing(&from, &to);

        // Assert
        let error = result.expect_err("a name that is taken must be refused");
        assert_eq!(error.kind(), ErrorKind::AlreadyExists, "is a folder: {is_folder}: {error}");
        assert_eq!(names_in(folder.path()), ["Basket.cs", "Hamper.cs"], "is a folder: {is_folder}");
        assert_eq!(fs::read_to_string(&from).ok().as_deref(), Some("basket"), "is a folder: {is_folder}");
        assert_eq!(to.is_dir(), is_folder);
    }
}

/// Covers FILEOP-076: the letter case alone can change, also where both names mean the same file.
#[test]
fn rename_without_replacing_when_only_the_letter_case_changes_should_change_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let (from, to) = (folder.path().join("basket.cs"), folder.path().join("Basket.cs"));
    fs::write(&from, "basket").expect("the file can be written");

    // Act
    let result = rename_without_replacing(&from, &to);

    // Assert
    assert!(result.is_ok(), "unexpected result: {result:?}");
    assert_eq!(names_in(folder.path()), ["Basket.cs"]);
    assert_eq!(fs::read_to_string(&to).ok().as_deref(), Some("basket"));
}

/// Covers RENAME-037: a file that is not there is told, and nothing is made.
#[test]
fn rename_without_replacing_when_the_file_is_gone_should_say_so() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");

    // Act
    let result = rename_without_replacing(&folder.path().join("Basket.cs"), &folder.path().join("Hamper.cs"));

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(ErrorKind::NotFound));
    assert_eq!(names_in(folder.path()), [""; 0]);
}

/// Covers RENAME-037 and FILEOP-076: a name is taken by another file or folder, and not by the file itself in another letter case.
#[test]
fn is_name_taken_when_asked_should_tell_other_entries_from_the_file_itself() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let from = folder.path().join("basket.cs");
    fs::write(&from, "").expect("the file can be written");
    fs::write(folder.path().join("Crate.cs"), "").expect("the file can be written");
    fs::create_dir_all(folder.path().join("Hamper.cs")).expect("the folder can be made");
    let cases = [("Box.cs", false), ("Basket.cs", false), ("Crate.cs", true), ("Hamper.cs", true), ("basket.cs", true)];

    for (name, expected) in cases {
        // Act
        let is_taken = is_name_taken(&from, &folder.path().join(name));

        // Assert
        assert_eq!(is_taken.ok(), Some(expected), "case: {name}");
    }
}

/// Covers FILEOP-074, FILEOP-076 and FILEOP-078: a folder gets another name with everything in it, also one that differs in its letter case only.
#[test]
fn rename_without_replacing_when_a_folder_is_renamed_should_keep_what_is_in_it() {
    for new_name in ["Entities", "models"] {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be made");
        let (from, to) = (folder.path().join("Models"), folder.path().join(new_name));
        fs::create_dir_all(from.join("Deep")).expect("the folder can be made");
        fs::write(from.join("Deep").join("Order.cs"), "order").expect("the file can be written");

        // Act
        let result = rename_without_replacing(&from, &to);

        // Assert
        assert!(result.is_ok(), "unexpected result for {new_name}: {result:?}");
        assert_eq!(names_in(folder.path()), [new_name]);
        assert_eq!(fs::read_to_string(to.join("Deep").join("Order.cs")).ok().as_deref(), Some("order"), "case: {new_name}");
    }
}

/// Covers FILEOP-003 and FILEOP-074: a folder never replaces another one, not even an empty one, nor a file.
#[test]
fn rename_without_replacing_when_a_folder_would_replace_something_should_change_nothing() {
    for is_folder in [false, true] {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be made");
        let (from, to) = (folder.path().join("Entities"), folder.path().join("Models"));
        fs::create_dir_all(&from).expect("the folder can be made");
        fs::write(from.join("Order.cs"), "order").expect("the file can be written");
        if is_folder { fs::create_dir_all(&to) } else { fs::write(&to, "") }.expect("the other entry can be made");

        // Act
        let result = rename_without_replacing(&from, &to);

        // Assert
        assert_eq!(result.map_err(|error| error.kind()), Err(ErrorKind::AlreadyExists), "is a folder: {is_folder}");
        assert_eq!(names_in(folder.path()), ["Entities", "Models"], "is a folder: {is_folder}");
        assert_eq!((names_in(&from), to.is_dir()), (vec!["Order.cs".to_owned()], is_folder));
    }
}
