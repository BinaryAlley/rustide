//! Unit tests for [`ProjectItems`].

use std::{path::Path, ptr};

use rustide_host_protocol::ProjectItem;
use rustide_platform::is_same_path;

use crate::ProjectItems;

/// Returns an item for each of `names`, in the folder `/solutions/App`.
fn items(names: &[&str]) -> Vec<ProjectItem> {
    let item = |name: &&str| ProjectItem { item_type: "Compile".to_owned(), path: format!("/solutions/App/{name}"), link: None, dependent_upon: None };
    names.iter().map(item).collect()
}

/// Returns the last names of `found`.
fn names<'items>(found: impl IntoIterator<Item = &'items ProjectItem>) -> Vec<&'items str> {
    found.into_iter().filter_map(|item| item.path.rsplit('/').next()).collect()
}

/// Covers AGENTS.md rules 24 and 25: however many items there are, adding some copies none of them, and the list from before stays as it was.
#[test]
fn with_when_items_are_added_should_share_the_others_and_leave_the_earlier_list_as_it_is() {
    // Arrange
    let evaluated = ProjectItems::new(items(&["One.cs", "Two.cs"]));

    // Act
    let once = evaluated.with(items(&["Three.cs"]));
    let twice = once.with(items(&["Four.cs", "Five.cs"]));

    // Assert
    assert_eq!(names(evaluated.iter()), ["One.cs", "Two.cs"]);
    assert_eq!(names(once.iter()), ["One.cs", "Two.cs", "Three.cs"]);
    assert_eq!(names(twice.iter()), ["One.cs", "Two.cs", "Three.cs", "Four.cs", "Five.cs"]);
    assert!(once.iter().zip(twice.iter()).all(|(before, after)| ptr::eq(before, after)), "the items are the same ones, not copies");
}

#[test]
fn len_and_is_empty_when_items_came_in_several_groups_should_count_all_of_them() {
    // Arrange
    let empty = ProjectItems::new(Vec::new());
    let cases = [
        ("none", empty.clone(), 0),
        ("only added ones", empty.with(items(&["One.cs"])), 1),
        ("both", ProjectItems::new(items(&["One.cs", "Two.cs"])).with(items(&["Three.cs"])), 3),
    ];

    for (case, list, expected) in cases {
        // Act
        let counted = (list.len(), list.is_empty());

        // Assert
        assert_eq!(counted, (expected, expected == 0), "case: {case}");
    }
}

#[test]
fn latest_when_items_were_added_should_be_those_of_the_last_addition() {
    // Arrange
    let evaluated = ProjectItems::new(items(&["One.cs", "Two.cs"]));
    let added = evaluated.with(items(&["Three.cs"])).with(items(&["Four.cs", "Five.cs"]));

    // Act
    let latest = [&evaluated, &added].map(|list| names(list.latest()));

    // Assert
    assert_eq!(latest, [["One.cs", "Two.cs"], ["Four.cs", "Five.cs"]]);
}

/// Covers FILEOP-012: a path is found in the evaluated and in the added items, in any spelling that the disk takes for the same.
#[test]
fn contains_when_a_path_is_evaluated_or_added_should_find_it_before_and_after_the_paths_are_collected() {
    // Arrange
    let list = ProjectItems::new(items(&["One.cs"])).with(items(&["Two.cs"]));
    let has_other_spelling = is_same_path(Path::new("/ONE.cs"), Path::new("/One.cs"));
    let cases = [("One.cs", true), ("Two.cs", true), ("Three.cs", false), ("ONE.cs", has_other_spelling)];
    let find = || cases.map(|(name, _)| list.contains(&Path::new("/solutions/App").join(name)));

    // Act
    let at_first = find();
    list.collect_paths();
    let collected = find();

    // Assert
    let expected = cases.map(|(_, is_there)| is_there);
    assert_eq!([at_first, collected], [expected; 2]);
}

#[test]
fn eq_when_the_same_items_came_in_other_groups_should_be_true() {
    // Arrange
    let all_at_once = ProjectItems::new(items(&["One.cs", "Two.cs"]));
    let cases = [
        ("the second one added", ProjectItems::new(items(&["One.cs"])).with(items(&["Two.cs"])), true),
        ("one missing", ProjectItems::new(items(&["One.cs"])), false),
        ("another order", ProjectItems::new(items(&["Two.cs", "One.cs"])), false),
    ];

    for (case, other, expected) in cases {
        // Act
        let is_equal = all_at_once == other;

        // Assert
        assert_eq!(is_equal, expected, "case: {case}");
    }
}
