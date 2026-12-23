//! Unit tests for [`SymbolResultsRows`].

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use rustide_language::{DescriptionPart, SymbolLocation};
use rustide_syntax::Classification;
use rustide_user_interface::ListRows;

use crate::symbol_results_rows::{SymbolResultEntry, SymbolResultGroup, SymbolResultKey, SymbolResultRowRef, SymbolResultsRows};

/// Returns an entry with the code label `code`, in the file `file_name` of `project`.
fn entry(code: &str, file_name: &str, project: &str) -> SymbolResultEntry {
    let path = PathBuf::from(file_name);
    SymbolResultEntry {
        code: code.to_owned(),
        code_parts: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        path,
        file_name: file_name.to_owned(),
        path_text: file_name.to_owned(),
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 2,
        project: project.to_owned(),
    }
}

/// Returns rows of two groups: `Alpha` with two places and `Miscellaneous Files` with one.
fn rows(collapsed: &[&str]) -> SymbolResultsRows {
    let entries =
        Arc::from([entry("class One", "One.cs", "Alpha"), entry("class Two", "Two.cs", "Alpha"), entry("class Three", "Three.cs", "Miscellaneous Files")]);
    let groups = Arc::from([
        SymbolResultGroup { project: "Alpha".to_owned(), first: 0, count: 2 },
        SymbolResultGroup { project: "Miscellaneous Files".to_owned(), first: 2, count: 1 },
    ]);
    let collapsed: HashSet<String> = collapsed.iter().map(|name| (*name).to_owned()).collect();
    SymbolResultsRows::new(entries, groups, &collapsed)
}

/// Covers GODEF-004: the rows show each group's heading followed by its places, and every row has a stable key and position.
#[test]
fn new_when_no_group_is_collapsed_should_list_the_headings_and_places_in_order() {
    // Arrange
    let rows = rows(&[]);

    // Act
    let keys: Vec<Option<SymbolResultKey>> = (0..rows.row_count()).map(|position| rows.key_at(position)).collect();
    let positions: Vec<Option<usize>> = keys.iter().flatten().map(|key| rows.position(*key)).collect();
    let classes: Vec<&str> = (0..rows.row_count())
        .filter_map(|position| match rows.row_at(position)? {
            SymbolResultRowRef::Group(group) => Some(group.project.as_str()),
            SymbolResultRowRef::Location(entry) => Some(entry.code.as_str()),
        })
        .collect();

    // Assert
    assert_eq!(
        keys,
        [
            Some(SymbolResultKey::Group(0)),
            Some(SymbolResultKey::Location(0)),
            Some(SymbolResultKey::Location(1)),
            Some(SymbolResultKey::Group(1)),
            Some(SymbolResultKey::Location(2)),
        ]
    );
    assert_eq!(positions, [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(classes, ["Alpha", "class One", "class Two", "Miscellaneous Files", "class Three"]);
    assert_eq!(rows.entry_at(0).map(|entry| entry.code.as_str()), None, "a heading is no place");
}

/// Covers GODEF-004: a collapsed group keeps its heading and hides its places, whose keys no longer have a position.
#[test]
fn new_when_a_group_is_collapsed_should_hide_its_places_and_keep_the_heading() {
    // Arrange and Act
    let rows = rows(&["Alpha"]);

    // Assert
    assert_eq!(rows.row_count(), 3);
    assert_eq!(rows.key_at(0), Some(SymbolResultKey::Group(0)));
    assert_eq!(rows.key_at(1), Some(SymbolResultKey::Group(1)));
    assert_eq!(rows.key_at(2), Some(SymbolResultKey::Location(2)));
    assert_eq!(rows.position(SymbolResultKey::Location(0)), None);
    assert_eq!(rows.position(SymbolResultKey::Location(2)), Some(2));
    assert_eq!(rows.entry_at(1).map(|entry| entry.code.as_str()), None);
}

/// Covers GODEF-017: a heading whose places are hidden is collapsed, one that is followed by its places is not, and a place is never.
#[test]
fn is_collapsed_at_when_a_group_hides_its_places_should_be_true_for_its_heading_only() {
    // Arrange
    let (expanded, collapsed, both) = (rows(&[]), rows(&["Alpha"]), rows(&["Alpha", "Miscellaneous Files"]));
    let of = |rows: &SymbolResultsRows| (0..=rows.row_count()).map(|position| rows.is_collapsed_at(position)).collect::<Vec<bool>>();

    // Act
    let states = [of(&expanded), of(&collapsed), of(&both)];

    // Assert
    assert_eq!(states[0], [false, false, false, false, false, false], "no group is collapsed, and past the last row nothing is");
    assert_eq!(states[1], [true, false, false, false]);
    assert_eq!(states[2], [true, true, false]);
}

/// Covers GODEF-004 and GODEF-014: whichever of several groups are collapsed, every row has the key of its heading or place, every key of a row that is
/// shown finds that row again, and a hidden place, a place or a group that does not exist and a position past the last row have none.
#[test]
fn key_at_when_some_of_several_groups_are_collapsed_should_give_every_row_its_key_and_every_key_its_row() {
    let sizes = [("Alpha", 2_usize), ("Beta", 3), ("Gamma", 1)];
    let cases: [&[&str]; 7] = [&[], &["Alpha"], &["Beta"], &["Gamma"], &["Alpha", "Beta"], &["Beta", "Gamma"], &["Alpha", "Beta", "Gamma"]];

    for collapsed_names in cases {
        // Arrange
        let mut entries = Vec::new();
        let mut groups = Vec::new();
        let mut expected = Vec::new();
        let mut hidden = Vec::new();
        for (group_index, (project, count)) in sizes.into_iter().enumerate() {
            let first = entries.len();
            groups.push(SymbolResultGroup { project: project.to_owned(), first, count });
            expected.push(SymbolResultKey::Group(group_index));
            for index in first..first + count {
                entries.push(entry("class Each", "Each.cs", project));
                if collapsed_names.contains(&project) {
                    hidden.push(SymbolResultKey::Location(index));
                } else {
                    expected.push(SymbolResultKey::Location(index));
                }
            }
        }
        let collapsed: HashSet<String> = collapsed_names.iter().map(|name| (*name).to_owned()).collect();

        // Act
        let rows = SymbolResultsRows::new(Arc::from(entries), Arc::from(groups), &collapsed);

        // Assert
        let keys: Vec<SymbolResultKey> = (0..rows.row_count()).filter_map(|position| rows.key_at(position)).collect();
        let positions: Vec<Option<usize>> = keys.iter().map(|key| rows.position(*key)).collect();
        assert_eq!(keys, expected, "collapsed: {collapsed_names:?}");
        assert_eq!(positions, (0..expected.len()).map(Some).collect::<Vec<Option<usize>>>(), "collapsed: {collapsed_names:?}");
        assert_eq!(hidden.iter().filter_map(|key| rows.position(*key)).count(), 0, "collapsed: {collapsed_names:?}: a hidden place has no row");
        assert_eq!((rows.key_at(expected.len()), rows.row_at(expected.len()).is_some()), (None, false), "collapsed: {collapsed_names:?}");
        assert_eq!(rows.position(SymbolResultKey::Location(6)), None, "collapsed: {collapsed_names:?}: the results have six places");
        assert_eq!(rows.position(SymbolResultKey::Group(3)), None, "collapsed: {collapsed_names:?}: the results have three groups");
    }
}

/// Covers GODEF-015: the label a person reads is the texts of the parts joined, and the parts keep what colors them.
#[test]
fn new_when_the_code_has_parts_should_join_their_texts_and_keep_the_parts() {
    // Arrange
    let keyword = DescriptionPart { text: "class".to_owned(), classification: Some(Classification::KEYWORD) };
    let space = DescriptionPart { text: " ".to_owned(), classification: None };
    let name = DescriptionPart { text: "Shélf𝄞".to_owned(), classification: Some(Classification::TYPE_CLASS) };
    let cases = [("three parts", vec![keyword.clone(), space, name], "class Shélf𝄞"), ("one part", vec![keyword], "class"), ("no parts", Vec::new(), "")];

    for (case, code, expected) in cases {
        let location = SymbolLocation { path: PathBuf::from("Shelf.cs"), start_line: 1, start_column: 7, end_line: 1, end_column: 12, code: code.clone() };

        // Act
        let entry = SymbolResultEntry::new(&location, "Alpha".to_owned());

        // Assert
        assert_eq!((entry.code.as_str(), &entry.code_parts), (expected, &code), "case: {case}");
    }
}
