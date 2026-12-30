//! Integration tests for [`RememberedDocumentGroups`] (specs/shell/solution-folder-state.md, SOLSTATE-037).

use std::fs;

use rustide_workspace::{RememberedDocumentGroup, RememberedDocumentGroups, SolutionStateFolder, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns the content of a file of remembered groups with `groups`, as JSON.
fn content(groups: &Value) -> Vec<u8> {
    json!({ "kind": "document-groups", "format": 1, "groups": groups }).to_string().into_bytes()
}

/// Returns two groups of a solution in the folder `folder` of `files`.
fn two_groups(files: &SolutionOnDisk, folder: &str) -> RememberedDocumentGroups {
    let first = RememberedDocumentGroup { is_below: true, share: 0.75, documents: vec![files.path(&format!("{folder}/App/a.cs"))], tabs: vec![1, 4] };
    let second = RememberedDocumentGroup { is_below: true, share: 0.25, documents: vec![files.path("Outside/b.cs")], tabs: Vec::new() };
    RememberedDocumentGroups { groups: vec![first, second] }
}

/// Covers SOLSTATE-037: what was written is read again, and paths inside the solution's folder are found where it is by then.
#[test]
fn read_when_the_solution_folder_was_moved_should_return_the_groups_with_the_paths_there() {
    // Arrange
    let files = SolutionOnDisk::new();
    let remembered = two_groups(&files, "Shop");

    // Act
    remembered.write(&files.state_folder()).expect("the folder is writable");
    let read = RememberedDocumentGroups::read(&files.state_folder());
    fs::rename(files.solution_folder(), files.path("Moved")).expect("the folder can be renamed");
    let read_after = RememberedDocumentGroups::read(&SolutionStateFolder::new(&files.path("Moved/Shop.slnx"), &files.key_folder()));

    // Assert
    assert_eq!(read, Some(remembered));
    assert_eq!(read_after, Some(two_groups(&files, "Moved")));
}

/// Covers SOLSTATE-037: with one group there is nothing to remember, and what was is gone.
#[test]
fn write_when_there_is_one_group_should_remove_the_file() {
    // Arrange
    let files = SolutionOnDisk::new();
    let several = two_groups(&files, "Shop");
    several.write(&files.state_folder()).expect("the folder is writable");
    let one = RememberedDocumentGroups { groups: several.groups.into_iter().take(1).collect() };

    // Act
    one.write(&files.state_folder()).expect("the folder is writable");

    // Assert
    assert_eq!(RememberedDocumentGroups::read(&files.state_folder()), None);
}

/// Covers SOLSTATE-037: what makes no sense in a group is left out, and the rest of it stays.
#[test]
fn read_when_parts_of_a_group_make_no_sense_should_leave_these_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    let hostile = json!([
        null,
        { "isBelow": 7, "share": "wide", "documents": "a.cs", "tabs": { "0": 1 } },
        { "share": -3, "documents": ["../a.cs", "a\u{0}.cs", 5, "App/a.cs"], "tabs": [-1, 1.5, "2", 3] },
        { "share": 1e300 },
    ]);
    files.remember("document-groups.json", &content(&hostile));

    // Act
    let read = RememberedDocumentGroups::read(&files.state_folder()).unwrap_or_default().groups;

    // Assert
    let empty = RememberedDocumentGroup { is_below: false, share: 1.0, documents: Vec::new(), tabs: Vec::new() };
    assert_eq!(read.len(), 4);
    assert_eq!((&read[0], &read[1], &read[3]), (&empty, &empty, &empty));
    assert_eq!((&read[2].documents, &read[2].tabs), (&vec![files.path("Shop/App/a.cs")], &vec![3]));
    assert!(read[2].share > 0.0 && read[2].share < 1.0, "{}", read[2].share);
}

/// Covers SOLSTATE-005 and SOLSTATE-037: what is no list of groups counts as not there, and no list is too long to be read.
#[test]
fn read_when_the_file_is_hostile_should_return_nothing_or_a_bounded_list() {
    // Arrange
    let files = SolutionOnDisk::new();
    let many = Value::from(vec![json!({}); 5_000]);
    let cases = [
        ("no JSON", b"\0\xFF{".to_vec(), None),
        ("another kind", json!({ "kind": "open-tabs", "format": 1, "groups": [] }).to_string().into_bytes(), None),
        ("a later format", json!({ "kind": "document-groups", "format": 2, "groups": [] }).to_string().into_bytes(), None),
        ("no list", content(&json!({})), None),
        ("many groups", content(&many), Some(5_000)),
    ];

    for (case, bytes, written) in cases {
        files.remember("document-groups.json", &bytes);

        // Act
        let read = RememberedDocumentGroups::read(&files.state_folder());

        // Assert
        assert_eq!(read.is_some(), written.is_some(), "case: {case}");
        assert!(read.is_none_or(|groups| written.is_some_and(|count| groups.groups.len() < count)), "case: {case}");
    }
}
