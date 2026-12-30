//! Integration tests for [`RememberedWindowPlace`] (specs/shell/solution-folder-state.md, SOLSTATE-016).

use rustide_workspace::{RememberedWindowPlace, SolutionStateError, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns the place with `value`.
fn place(value: Value) -> RememberedWindowPlace {
    RememberedWindowPlace { value: Some(value) }
}

/// Covers SOLSTATE-016: each window has its own file, and one that is damaged costs nothing but its own window.
#[test]
fn read_when_several_windows_were_written_should_return_each_by_itself() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    place(json!({ "expanded": ["a"] })).write(&folder, "tree").expect("the folder is writable");
    place(json!({ "expanded": ["b"] })).write(&folder, "changes").expect("the folder is writable");
    place(json!(3)).write(&folder, "damaged").expect("the folder is writable");
    folder.write(&SolutionOnDisk::state_name("windows/damaged.json"), b"{\"kind\":\"window\"").expect("the folder is writable");

    // Act
    let read = ["tree", "changes", "damaged", "never-written"].map(|window| RememberedWindowPlace::read(&folder, window));

    // Assert
    assert_eq!(
        read,
        [place(json!({ "expanded": ["a"] })), place(json!({ "expanded": ["b"] })), RememberedWindowPlace::default(), RememberedWindowPlace::default()]
    );
}

/// Covers SOLSTATE-004: a window that shows what it shows at first has no file, and nothing is created for it.
#[test]
fn write_when_there_is_no_value_should_remove_the_file_and_create_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();

    // Act
    let written_first = RememberedWindowPlace::default().write(&folder, "tree");
    let is_created = folder.path().exists();
    place(json!([1])).write(&folder, "tree").expect("the folder is writable");
    let written_last = RememberedWindowPlace::default().write(&folder, "tree");

    // Assert
    assert_eq!((written_first, written_last), (Ok(()), Ok(())));
    assert!(!is_created);
    assert_eq!(RememberedWindowPlace::read(&folder, "tree"), RememberedWindowPlace::default());
}

/// Covers SOLSTATE-016 and SOLSTATE-046: what is no place of a window of this format, or is too long, counts as not there.
#[test]
fn read_when_the_file_is_another_one_should_have_no_value() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let too_long = json!({ "kind": "window", "format": 1, "place": "a".repeat(16 * 1_048_576) });
    let others = [
        json!(null),
        json!([]),
        json!({ "kind": "documents", "format": 1, "place": 1 }),
        json!({ "kind": "window", "format": 2, "place": 1 }),
        json!({ "kind": "window", "format": 1 }),
        json!({ "kind": "window", "format": 1, "place": null }),
        too_long,
    ];

    for content in others {
        folder.write(&SolutionOnDisk::state_name("windows/tree.json"), content.to_string().as_bytes()).expect("the folder is writable");

        // Act
        let read = RememberedWindowPlace::read(&folder, "tree");

        // Assert
        assert_eq!(read, RememberedWindowPlace::default(), "content: {:.80}", content.to_string());
    }
}

/// Covers SOLSTATE-016: the name of a window leads to no other folder.
#[test]
fn write_when_the_name_leads_elsewhere_should_return_invalid_name_error() {
    // Arrange
    let files = SolutionOnDisk::new();

    // Act
    let written = place(json!(1)).write(&files.state_folder(), "../documents");

    // Assert
    assert!(matches!(written, Err(SolutionStateError::InvalidName { .. })), "{written:?}");
    assert_eq!(RememberedWindowPlace::read(&files.state_folder(), "../documents"), RememberedWindowPlace::default());
}

/// Covers SOLSTATE-001: the folder tells which solution it belongs to.
#[test]
fn solution_path_when_the_folder_is_named_should_return_the_path_of_the_solution_file() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();

    // Act
    let path = folder.solution_path();

    // Assert
    assert_eq!(path.file_name(), folder.path().file_name());
    assert!(folder.is_beside(&path));
}
