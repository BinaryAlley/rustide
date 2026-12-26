//! Integration tests for [`ProjectChoicesFile`] (NEWPROJ-112, NEWPROJ-113). Every file is in a temporary folder.

use std::{env, fs, thread};

use rustide_workspace::{ProjectChoices, ProjectChoicesFile, ProjectChoicesFileError, UsedProjectKind};
use serde_json::{Value, json};

/// Returns the full path of the folder `name`, which does not have to exist.
fn location(name: &str) -> String {
    env::temp_dir().join("choices").join(name).to_string_lossy().into_owned()
}

/// Returns the kind `kind` for `language`.
fn used(kind: &str, language: Option<&str>) -> UsedProjectKind {
    UsedProjectKind { kind: kind.to_owned(), language: language.map(str::to_owned), group: None }
}

#[test]
fn change_when_there_is_no_file_should_write_one_that_reads_the_same() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path().join("not-there-yet"));
    let before = file.read();
    let wanted = ProjectChoices { locations: vec![location("one")], is_same_directory: true, kinds: vec![used("console", Some("C#")), used("river", None)] };

    // Act
    let changed = file.change(|choices| choices.clone_from(&wanted));

    // Assert
    assert_eq!(before, Ok(ProjectChoices::default()));
    assert_eq!((changed, file.read()), (Ok(wanted.clone()), Ok(wanted)));
}

#[test]
fn change_when_there_are_too_many_should_keep_the_first_ones() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path());

    // Act
    let changed = file.change(|choices| {
        choices.locations = (0..=ProjectChoicesFile::CAPACITY).map(|number| location(&number.to_string())).collect();
        choices.kinds = (0..=ProjectChoicesFile::CAPACITY).map(|number| used(&number.to_string(), None)).collect();
    });

    // Assert
    let read = file.read().expect("the file can be read");
    assert_eq!((read.locations.len(), read.kinds.len()), (ProjectChoicesFile::CAPACITY, ProjectChoicesFile::CAPACITY));
    assert_eq!((read.locations.first(), read.kinds.first()), (Some(&location("0")), Some(&used("0", None))));
    assert_eq!(changed, Ok(read));
}

#[test]
fn change_when_several_write_at_once_should_lose_none() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let names = ["a", "b", "c", "d", "e", "f"];

    // Act
    thread::scope(|scope| {
        for name in names {
            let file = ProjectChoicesFile::new(folder.path());
            scope.spawn(move || file.change(|choices| choices.kinds.insert(0, used(name, None))).expect("the file can be written"));
        }
    });

    // Assert
    let read = ProjectChoicesFile::new(folder.path()).read().expect("the file can be read");
    let mut kinds: Vec<String> = read.kinds.into_iter().map(|known| known.kind).collect();
    kinds.sort();
    assert_eq!(kinds, names);
}

#[test]
fn read_when_the_file_makes_no_sense_should_fail_and_keep_it_aside() {
    for text in ["{ \"format\": 1, \"kinds\": [", "nothing", "[1]", "{ \"kinds\": [] }", "{ \"format\": 0 }"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let file = ProjectChoicesFile::new(folder.path());
        fs::write(file.path(), text).expect("the file can be written");

        // Act
        let result = file.read();

        // Assert
        assert!(matches!(result, Err(ProjectChoicesFileError::Unusable { .. })), "case: {text}: {result:?}");
        assert_eq!(fs::read_to_string(folder.path().join("new-project.broken.json")).ok().as_deref(), Some(text));
        assert!(file.change(|choices| choices.is_same_directory = true).is_ok_and(|choices| choices.is_same_directory), "case: {text}");
    }
}

#[test]
fn read_when_some_of_it_makes_no_sense_should_return_the_rest() {
    // Arrange
    let one = location("one");
    let kinds =
        json!([7, null, {}, { "kind": "" }, { "kind": 1 }, { "kind": "console", "language": 3 }, { "kind": "river" }, { "kind": "wpf", "language": "C#" }]);
    let some = ProjectChoices { locations: vec![one.clone()], is_same_directory: false, kinds: vec![used("river", None), used("wpf", Some("C#"))] };
    let cases = [
        (json!({ "format": 1, "locations": [7, "relative/folder", "", one, null], "sameDirectory": "yes", "kinds": kinds }), some),
        (json!({ "format": 1, "locations": one, "sameDirectory": 1, "kinds": { "kind": "river" } }), ProjectChoices::default()),
    ];

    for (content, expected) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let file = ProjectChoicesFile::new(folder.path());
        fs::write(file.path(), content.to_string()).expect("the file can be written");

        // Act
        let result = file.read();

        // Assert
        assert_eq!(result, Ok(expected), "case: {content}");
    }
}

#[test]
fn change_when_the_file_has_fields_of_others_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path());
    fs::write(file.path(), json!({ "format": 1, "pinned": ["x"] }).to_string()).expect("the file can be written");

    // Act
    file.change(|choices| choices.kinds.push(used("console", Some("C#")))).expect("the file can be written");

    // Assert
    let content: Value = fs::read(file.path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let kinds = json!([{ "kind": "console", "language": "C#" }]);
    assert_eq!(content, json!({ "format": 1, "locations": [], "sameDirectory": false, "kinds": kinds, "pinned": ["x"] }));
}

#[test]
fn change_when_a_newer_rustide_wrote_the_file_should_fail_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path());
    let newer = json!({ "format": 2, "kinds": { "a": 1 } }).to_string();
    fs::write(file.path(), &newer).expect("the file can be written");

    // Act
    let result = file.change(|choices| choices.is_same_directory = true);

    // Assert
    let expected = Err(ProjectChoicesFileError::Newer { path: file.path().to_path_buf(), format: 2 });
    assert_eq!((result, file.read()), (expected.clone(), expected));
    assert_eq!(fs::read_to_string(file.path()).ok(), Some(newer));
}

/// Covers NEWPROJ-117: the group of a kind is kept, and a kind of an older file, or with a group that makes no sense, has none.
#[test]
fn read_when_kinds_have_a_group_should_return_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path());
    let kinds = json!([{ "kind": "console", "group": "Own" }, { "kind": "river" }, { "kind": "lake", "group": 7 }]);
    fs::write(file.path(), json!({ "format": 1, "kinds": kinds }).to_string()).expect("the file can be written");
    let own = UsedProjectKind { group: Some("Own".to_owned()), ..used("console", None) };

    // Act
    let read = file.read().expect("the file can be read");

    // Assert
    assert_eq!(read.kinds, [own, used("river", None), used("lake", None)]);
    assert_eq!(file.change(|choices| choices.is_same_directory = true).map(|choices| choices.kinds), Ok(read.kinds));
}
