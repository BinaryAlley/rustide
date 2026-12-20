//! Integration tests for [`RecentSolutionsFile`] (RECENTSLN-002, RECENTSLN-003, RECENTSLN-005). Every file is in a temporary folder.

use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
};

use rustide_workspace::{RecentSolutionChange, RecentSolutionsFile, RecentSolutionsFileError};
use serde_json::{Value, json};

/// The name of the file.
const FILE: &str = "recent-solutions.json";

/// Returns the path of the solution `name`, which does not have to exist.
fn solution(name: &str) -> PathBuf {
    env::temp_dir().join("recent").join(format!("{name}.slnx"))
}

/// Returns the paths of the solutions `names`.
fn solutions(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| solution(name)).collect()
}

/// Returns what the file in `folder` holds, or null when it is not JSON.
fn json_in(folder: &Path) -> Value {
    fs::read(folder.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

#[test]
fn change_when_solutions_are_opened_should_put_each_once_at_the_top() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = RecentSolutionsFile::new(folder.path().join("not-there-yet"));
    let before = file.read();

    // Act
    let lists: Vec<_> = ["One", "Two", "Three", "One"].into_iter().map(|name| file.change(&RecentSolutionChange::Opened(solution(name)))).collect();

    // Assert
    assert_eq!(before, Ok(Vec::new()));
    assert_eq!(lists.last(), Some(&Ok(solutions(&["One", "Three", "Two"]))));
    assert_eq!(RecentSolutionsFile::new(folder.path().join("not-there-yet")).read(), Ok(solutions(&["One", "Three", "Two"])));
    assert_eq!(file.change(&RecentSolutionChange::Removed(solution("Three"))), Ok(solutions(&["One", "Two"])));
}

#[test]
fn change_when_there_are_too_many_should_drop_those_opened_longest_ago() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = RecentSolutionsFile::new(folder.path());
    for number in 0..RecentSolutionsFile::CAPACITY {
        file.change(&RecentSolutionChange::Opened(solution(&number.to_string()))).expect("the file can be written");
    }

    // Act
    let list = file.change(&RecentSolutionChange::Opened(solution("Last"))).expect("the file can be written");

    // Assert
    assert_eq!(list.len(), RecentSolutionsFile::CAPACITY);
    assert_eq!(list.first(), Some(&solution("Last")));
    assert!(!list.contains(&solution("0")) && list.contains(&solution("1")));
}

#[cfg(windows)]
#[test]
fn change_when_only_the_case_differs_should_keep_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = RecentSolutionsFile::new(folder.path());
    file.change(&RecentSolutionChange::Opened(solution("Shelf"))).expect("the file can be written");

    // Act
    let list = file.change(&RecentSolutionChange::Opened(solution("SHELF")));

    // Assert
    assert_eq!(list, Ok(solutions(&["SHELF"])));
}

#[test]
fn change_when_several_write_at_once_should_lose_none() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let names = ["A", "B", "C", "D", "E", "F", "G", "H"];

    // Act
    thread::scope(|scope| {
        for pair in names.chunks(2) {
            let file = RecentSolutionsFile::new(folder.path());
            scope.spawn(move || {
                for name in pair {
                    file.change(&RecentSolutionChange::Opened(solution(name))).expect("the file can be written");
                }
            });
        }
    });

    // Assert
    let mut list = RecentSolutionsFile::new(folder.path()).read().expect("the file can be read");
    list.sort();
    assert_eq!(list, solutions(&names));
}

#[test]
fn read_when_the_file_makes_no_sense_should_fail_and_keep_it_aside() {
    for text in ["{ \"format\": 1, \"solutions\": [", "no list", "[1]", "{ \"solutions\": [] }", "{ \"format\": 0 }"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let file = RecentSolutionsFile::new(folder.path());
        fs::write(file.path(), text).expect("the file can be written");

        // Act
        let result = file.read();

        // Assert
        assert!(result.is_err(), "case: {text}");
        assert_eq!(fs::read_to_string(folder.path().join("recent-solutions.broken.json")).ok().as_deref(), Some(text));
        assert_eq!(file.change(&RecentSolutionChange::Opened(solution("One"))), Ok(solutions(&["One"])), "case: {text}");
    }
}

#[test]
fn read_when_some_of_the_list_makes_no_sense_should_return_the_rest() {
    // Arrange
    let one = solution("One");
    let cases = [
        (json!([one, 7, null, "Relative.slnx", "", { "path": one }, one]), vec![one.clone()]),
        (json!({ "first": one }), Vec::new()),
        (json!("One.slnx"), Vec::new()),
        (Value::Null, Vec::new()),
    ];

    for (list, expected) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let file = RecentSolutionsFile::new(folder.path());
        fs::write(file.path(), json!({ "format": 1, "solutions": list }).to_string()).expect("the file can be written");

        // Act
        let result = file.read();

        // Assert
        assert_eq!(result, Ok(expected), "case: {list}");
    }
}

#[test]
fn change_when_the_file_has_fields_of_others_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = RecentSolutionsFile::new(folder.path());
    fs::write(file.path(), json!({ "format": 1, "solutions": [], "pinned": ["x"] }).to_string()).expect("the file can be written");

    // Act
    file.change(&RecentSolutionChange::Opened(solution("One"))).expect("the file can be written");

    // Assert
    assert_eq!(json_in(folder.path()), json!({ "format": 1, "solutions": [solution("One")], "pinned": ["x"] }));
}

#[test]
fn change_when_a_newer_rustide_wrote_the_file_should_fail_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = RecentSolutionsFile::new(folder.path());
    let newer = json!({ "format": 2, "solutions": { "a": 1 } });
    fs::write(file.path(), newer.to_string()).expect("the file can be written");

    // Act
    let result = file.change(&RecentSolutionChange::Opened(solution("One")));

    // Assert
    assert_eq!(file.read(), Err(RecentSolutionsFileError::Newer { path: file.path().to_path_buf(), format: 2 }));
    assert!(matches!(result, Err(RecentSolutionsFileError::Newer { format: 2, .. })), "{result:?}");
    assert_eq!(json_in(folder.path()), newer);
}
