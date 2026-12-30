//! Unit tests for which nodes are expanded.

use std::{collections::HashSet, sync::Arc};

use rustide_workspace::NodeKey;

use crate::expansion::Expansion;

/// Returns the key `text`.
fn key(text: &str) -> NodeKey {
    NodeKey::from(text)
}

#[test]
fn set_expanded_when_a_node_is_expanded_and_collapsed_should_change_that_node_only() {
    for (case, mut expansion, at_first) in [("everything collapsed", Expansion::none(), false), ("everything expanded", Expansion::all(), true)] {
        // Act
        expansion.set_expanded(&key("a"), !at_first);
        let changed = [expansion.is_expanded(&key("a")), expansion.is_expanded(&key("b"))];
        expansion.set_expanded(&key("a"), at_first);

        // Assert
        assert_eq!(changed, [!at_first, at_first], "case: {case}");
        assert_eq!(expansion.is_expanded(&key("a")), at_first, "case: {case}");
    }
}

#[test]
fn changes_since_when_nodes_were_expanded_and_collapsed_should_name_them() {
    for (case, mut earlier) in [("everything collapsed", Expansion::none()), ("everything expanded", Expansion::all())] {
        // Arrange
        let at_first = earlier.is_expanded(&key("a"));
        earlier.set_expanded(&key("kept"), !at_first);
        earlier.set_expanded(&key("back"), !at_first);
        let mut expansion = earlier.clone();
        let unchanged = expansion.changes_since(&earlier);

        // Act
        expansion.set_expanded(&key("new"), !at_first);
        expansion.set_expanded(&key("back"), at_first);
        let changes = expansion.changes_since(&earlier);

        // Assert
        assert_eq!(unchanged, Some(Vec::new()), "case: {case}");
        assert_eq!(changes.map(HashSet::from_iter), Some(HashSet::from([key("new"), key("back")])), "case: {case}");
        assert_eq!(earlier.is_expanded(&key("back")), !at_first, "case: {case}: the copy kept its own");
    }
}

#[test]
fn changes_since_when_everything_was_collapsed_in_between_should_return_none() {
    // Act
    let changes = Expansion::none().changes_since(&Expansion::all());

    // Assert
    assert_eq!(changes, None);
}

#[test]
fn listed_count_when_nodes_were_expanded_should_be_how_many_the_expansion_names() {
    // Arrange
    let mut expansion = Expansion::none();
    expansion.set_expanded(&key("a"), true);
    expansion.set_expanded(&key("b"), true);
    expansion.set_expanded(&key("a"), false);

    // Act
    let counts = [&Expansion::none(), &Expansion::all(), &expansion].map(Expansion::listed_count);

    // Assert
    assert_eq!(counts, [0, 0, 1]);
}

/// Covers FILEOP-080: what is expanded at and below a renamed node is expanded under the new key too, and nothing else is.
#[test]
fn follow_rename_when_a_folder_is_renamed_should_expand_the_new_keys_as_the_old_ones() {
    // Arrange
    let key = |name: &str| NodeKey::from(format!("project|/shop/Shop.csproj/{name}").as_str());
    let mut expansion = Expansion::none();
    for name in ["Old", "Old/Inner", "Older", "New/Gone"] {
        expansion.set_expanded(&key(name), true);
    }

    // Act
    let mut changed = expansion.follow_rename(&key("Old"), &key("New"));

    // Assert
    changed.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    assert_eq!(changed, [key("New"), key("New/Gone"), key("New/Inner")]);
    assert_eq!(["New", "New/Inner", "New/Gone", "Newer", "Older"].map(|name| expansion.is_expanded(&key(name))), [true, true, false, false, true]);
}

#[test]
fn expand_further_when_some_nodes_are_expanded_should_expand_the_others_too() {
    for (case, mut expansion) in [("everything collapsed", Expansion::none()), ("everything expanded", Expansion::all())] {
        // Arrange
        expansion.set_expanded(&key("expanded"), true);
        expansion.set_expanded(&key("collapsed"), false);
        let shared = expansion.clone();

        // Act
        expansion.expand_further(Arc::new(HashSet::from([key("collapsed"), key("new")])));

        // Assert
        assert!(["expanded", "collapsed", "new"].iter().all(|name| expansion.is_expanded(&key(name))), "case: {case}");
        assert!(!shared.is_expanded(&key("collapsed")), "case: {case}: a copy stays as it was");
    }
}

#[test]
fn expanded_keys_when_the_tree_starts_expanded_should_be_empty() {
    // Arrange
    let mut from_collapsed = Expansion::none();
    from_collapsed.set_expanded(&key("a"), true);

    // Act
    let keys = [from_collapsed.expanded_keys(), Expansion::all().expanded_keys()];

    // Assert
    assert_eq!(keys.map(|listed| listed.iter().cloned().collect::<Vec<_>>()), [vec![key("a")], Vec::new()]);
}
