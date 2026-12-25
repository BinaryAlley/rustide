//! Unit tests for [`SymbolResultsRows`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_language::{DescriptionPart, SymbolLocation};
use rustide_syntax::Classification;
use rustide_user_interface::ListRows;

use crate::{
    symbol_result_arrangement::{SymbolResultArrangement, SymbolResultGroup},
    symbol_result_files::SymbolResultFile,
    symbol_result_grouping::GroupLevel,
    symbol_result_places::SymbolResultPlaces,
    symbol_results_rows::{ArrangedPlaces, SymbolResultEntry, SymbolResultKey, SymbolResultRowRef, SymbolResultsRows},
};

/// Returns an entry with the code label `code`, in the file `file_name` of `project`.
fn entry(code: &str, file_name: &str, project: &str) -> SymbolResultEntry {
    SymbolResultEntry {
        code: code.to_owned(),
        code_parts: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        file: Arc::new(SymbolResultFile::new(0, Path::new(file_name))),
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 2,
        project: project.to_owned(),
        usage: None,
        first_edit: None,
    }
}

/// Returns the rows of `entries` in `groups`, of which those with the projects `collapsed` are collapsed. The groups are numbered in their order.
fn rows_of(entries: Vec<SymbolResultEntry>, groups: Vec<SymbolResultGroup>, collapsed: &[&str]) -> SymbolResultsRows {
    let numbers = groups.iter().enumerate().filter(|(_, group)| collapsed.contains(&group.project.as_str())).map(|(number, _)| number).collect();
    let group_numbers = (0..groups.len()).collect();
    let arrangement = Arc::new(SymbolResultArrangement::in_groups(&entries, groups));
    let mut places = SymbolResultPlaces::default();
    places.push(Arc::from(entries));
    SymbolResultsRows::new(ArrangedPlaces { places, arrangement, group_numbers, ..ArrangedPlaces::default() }, &numbers)
}

/// Returns rows of two groups: `Alpha` with two places and `Miscellaneous Files` with one.
fn rows(collapsed: &[&str]) -> SymbolResultsRows {
    let entries = vec![entry("class One", "One.cs", "Alpha"), entry("class Two", "Two.cs", "Alpha"), entry("class Three", "Three.cs", "Miscellaneous Files")];
    let groups = vec![SymbolResultGroup::of_project("Alpha".to_owned(), 0, 2), SymbolResultGroup::of_project("Miscellaneous Files".to_owned(), 2, 1)];
    rows_of(entries, groups, collapsed)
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
            groups.push(SymbolResultGroup::of_project(project.to_owned(), first, count));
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

        // Act
        let rows = rows_of(entries, groups, collapsed_names);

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
        let entry = SymbolResultEntry::new(&location, Arc::new(SymbolResultFile::new(0, &location.path)), "Alpha".to_owned());

        // Assert
        assert_eq!((entry.code.as_str(), &entry.code_parts), (expected, &code), "case: {case}");
    }
}

/// Covers FINDREF-007: groups stand in groups. A heading that holds others has no places of its own, one that is collapsed hides the headings in it too, and
/// every row that is shown is found by its key.
#[test]
fn new_when_groups_hold_groups_should_show_the_places_below_the_inner_ones() {
    let (location, group) = (SymbolResultKey::Location, SymbolResultKey::Group);
    let cases = [
        ("none", Vec::new(), vec![group(0), group(1), location(0), group(2), location(1), location(2), group(3), group(4), location(3)]),
        ("an inner one", vec![2], vec![group(0), group(1), location(0), group(2), group(3), group(4), location(3)]),
        ("an outer one", vec![0], vec![group(0), group(3), group(4), location(3)]),
        ("all", vec![0, 1, 2, 3, 4], vec![group(0), group(3)]),
    ];

    for (case, collapsed, expected) in cases {
        // Arrange
        let entries: Vec<_> = (0..4).map(|_| entry("Use();", "Each.cs", "Alpha")).collect();
        let outer = |project: &str, first, count| SymbolResultGroup::of_project(project.to_owned(), first, count);
        let inner = |project: &str, definition, first, count| SymbolResultGroup {
            definition: Some(definition),
            named: GroupLevel::Definition,
            level: 1,
            ..outer(project, first, count)
        };
        let groups = vec![outer("Alpha", 0, 3), inner("Alpha", 0, 0, 1), inner("Alpha", 1, 1, 2), outer("Beta", 3, 1), inner("Beta", 1, 3, 1)];
        let arrangement = Arc::new(SymbolResultArrangement::in_groups(&entries, groups));
        let mut places = SymbolResultPlaces::default();
        places.push(Arc::from(entries));

        // Act
        let arranged = ArrangedPlaces { places, arrangement, group_numbers: (0..5).collect(), ..ArrangedPlaces::default() };
        let rows = SymbolResultsRows::new(arranged, &collapsed.into_iter().collect());

        // Assert
        let keys: Vec<SymbolResultKey> = (0..rows.row_count()).filter_map(|position| rows.key_at(position)).collect();
        assert_eq!(keys, expected, "collapsed: {case}");
        let positions: Vec<Option<usize>> = keys.iter().map(|key| rows.position(*key)).collect();
        assert_eq!(positions, (0..expected.len()).map(Some).collect::<Vec<_>>(), "collapsed: {case}");
        assert_eq!(rows.depth(), 2, "collapsed: {case}");
    }
}

/// Covers FINDREF-017: the list view has the places alone.
#[test]
fn without_headings_when_there_are_groups_should_have_a_row_for_each_place_only() {
    // Arrange
    let grouped = rows(&["Alpha"]);

    // Act
    let plain = SymbolResultsRows::without_headings(grouped.arranged().clone());

    // Assert
    let keys: Vec<Option<SymbolResultKey>> = (0..plain.row_count()).map(|position| plain.key_at(position)).collect();
    assert_eq!(keys, [0, 1, 2].map(|index| Some(SymbolResultKey::Location(index))));
    assert_eq!((plain.depth(), plain.position(SymbolResultKey::Location(2)), plain.position(SymbolResultKey::Group(0))), (0, Some(2), None));
}
