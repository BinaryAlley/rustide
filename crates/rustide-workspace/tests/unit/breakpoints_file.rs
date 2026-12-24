//! Unit tests for [`BreakpointsFile`].

use std::{fs, path::Path};

use crate::{Breakpoint, BreakpointsFile, BreakpointsFileError, SourcePosition};

/// Returns a breakpoint on `line` of the file named `name` in `folder`.
fn breakpoint(folder: &Path, name: &str, line: u32, is_enabled: bool) -> Breakpoint {
    let at = |column| SourcePosition { line, column: Some(column) };
    Breakpoint { path: folder.join(name), statement: at(9)..at(20), is_enabled }
}

#[test]
fn read_when_file_does_not_exist_should_return_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());

    // Act
    let read = file.read(&folder.path().join("Shop.sln"));

    // Assert
    assert_eq!(read, Ok(Vec::new()));
}

/// Covers BREAKPOINT-004 and BREAKPOINT-017.
#[test]
fn write_when_called_for_two_solutions_should_keep_the_breakpoints_of_each() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let (shop, warehouse) = (folder.path().join("Shop.sln"), folder.path().join("Warehouse.sln"));
    let of_shop = [breakpoint(folder.path(), "Cart.cs", 5, true), breakpoint(folder.path(), "Cart.cs", 9, false)];
    let of_warehouse = [breakpoint(folder.path(), "Shelf.cs", 3, true)];
    file.write(&shop, &[breakpoint(folder.path(), "Old.cs", 1, true)]).expect("the file can be written");

    // Act
    file.write(&warehouse, &of_warehouse).expect("the file can be written");
    file.write(&shop, &of_shop).expect("the file can be written");

    // Assert
    assert_eq!(file.read(&shop), Ok(of_shop.to_vec()));
    assert_eq!(file.read(&warehouse), Ok(of_warehouse.to_vec()));
}

#[test]
fn write_when_there_are_no_breakpoints_should_forget_the_solution() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    file.write(&shop, &[breakpoint(folder.path(), "Cart.cs", 5, true)]).expect("the file can be written");

    // Act
    file.write(&shop, &[]).expect("the file can be written");

    // Assert
    let text = fs::read_to_string(file.path()).expect("the file can be read");
    assert!(!text.contains("Shop.sln"), "the solution is still there: {text}");
}

#[test]
fn write_when_there_are_too_many_solutions_should_forget_the_oldest() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let kept = [breakpoint(folder.path(), "Cart.cs", 5, true)];
    let solution = |number: usize| folder.path().join(format!("Shop{number}.sln"));

    // Act
    for number in 0..=super::CAPACITY {
        file.write(&solution(number), &kept).expect("the file can be written");
    }

    // Assert
    assert_eq!(file.read(&solution(0)), Ok(Vec::new()));
    assert_eq!(file.read(&solution(1)), Ok(kept.to_vec()));
}

#[test]
fn read_when_entries_make_no_sense_should_leave_them_out() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let cart = folder.path().join("Cart.cs").to_string_lossy().into_owned();
    let content = serde_json::json!({ "format": 1, "solutions": [{ "path": shop.to_string_lossy(), "breakpoints": [
        { "file": "Cart.cs", "line": 5, "column": 9, "endLine": 5, "endColumn": 20 },
        { "file": cart, "line": 0, "column": 9, "endLine": 5, "endColumn": 20 },
        { "file": cart, "line": 5, "column": 20, "endLine": 5, "endColumn": 9 },
        { "file": cart, "line": 99_999_999_999_u64, "column": 1, "endLine": 5, "endColumn": 9 },
        { "file": cart, "line": -4, "column": 1, "endLine": 5, "endColumn": 9 },
        { "file": cart },
        "nothing",
        { "file": cart, "line": 5, "column": 9, "endLine": 5, "endColumn": 20 },
    ]}]});
    fs::write(file.path(), content.to_string()).expect("the file can be written");

    // Act
    let read = file.read(&shop);

    // Assert
    assert_eq!(read, Ok(vec![breakpoint(folder.path(), "Cart.cs", 5, true)]));
}

#[test]
fn read_and_write_when_a_newer_rustide_wrote_the_file_should_return_newer_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let text = r#"{"format":99,"solutions":[]}"#;
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let read = file.read(&shop);
    let written = file.write(&shop, &[breakpoint(folder.path(), "Cart.cs", 5, true)]);

    // Assert
    let newer = BreakpointsFileError::Newer { path: file.path().to_path_buf(), format: 99 };
    assert_eq!((read, written), (Err(newer.clone()), Err(newer)));
    assert_eq!(fs::read_to_string(file.path()).expect("the file can be read"), text);
}

#[test]
fn read_when_file_makes_no_sense_should_keep_it_under_another_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    fs::write(file.path(), "not json").expect("the file can be written");

    // Act
    let read = file.read(&folder.path().join("Shop.sln"));

    // Assert
    assert!(matches!(read, Err(BreakpointsFileError::Unusable { .. })), "unexpected result: {read:?}");
    assert!(folder.path().join("breakpoints.broken.json").exists(), "the broken file is gone");
}
