//! Unit tests for [`SearchHistory`].

use rustide_workspace::{NodeKey, SearchQuery};
use serde_json::json;

use crate::search_history::{SearchHistory, SearchHistoryDirection, SearchPlace};

/// Returns the query for `text`.
fn query(text: &str) -> SearchQuery {
    SearchQuery::parse(text).expect("the text searches for something")
}

/// Returns the place of a search for `text` in which the node whose key is `selected` was selected last, if any.
fn search(text: &str, selected: Option<&str>) -> SearchPlace {
    SearchPlace::Search { query: query(text), selected: selected.map(NodeKey::from) }
}

/// Covers SESEARCH-090 and SETOOL-016.
#[test]
fn new_when_called_should_have_the_full_tree_as_its_only_place() {
    // Act
    let mut history = SearchHistory::new();

    // Assert
    assert!(!history.is_at_search() && !history.has_searches());
    for direction in [SearchHistoryDirection::Back, SearchHistoryDirection::Forward] {
        assert_eq!((history.neighbor(direction).cloned(), history.go(direction).cloned()), (None, None), "{direction:?}");
    }
}

/// Covers SESEARCH-091.
#[test]
fn record_search_when_a_search_is_current_should_replace_it_and_drop_what_is_ahead() {
    // Arrange
    let mut history = SearchHistory::new();
    history.record_search(query("customer"));
    history.record_home();
    history.record_search(query("order"));
    history.go(SearchHistoryDirection::Back);
    history.go(SearchHistoryDirection::Back);

    // Act
    history.record_search(query("helper"));

    // Assert
    assert!(history.is_at_search());
    assert_eq!(history.neighbor(SearchHistoryDirection::Forward), None);
    assert_eq!(history.go(SearchHistoryDirection::Back), Some(&SearchPlace::FullTree));
    assert_eq!(history.neighbor(SearchHistoryDirection::Back), None, "the places before it are the same as before");
    assert_eq!(history.neighbor(SearchHistoryDirection::Forward), Some(&search("helper", None)));
}

/// Covers SESEARCH-094.
#[test]
fn record_home_when_the_full_tree_is_current_should_change_nothing() {
    // Arrange
    let mut history = SearchHistory::new();
    history.record_search(query("customer"));
    history.go(SearchHistoryDirection::Back);

    // Act
    history.record_home();

    // Assert
    assert!(!history.is_at_search());
    assert_eq!(history.neighbor(SearchHistoryDirection::Forward), Some(&search("customer", None)));
}

/// Covers SESEARCH-096 and SESEARCH-097: the node is remembered for the search that is current, and nothing is for the full tree.
#[test]
fn remember_selected_when_called_should_keep_the_node_with_the_current_search_only() {
    // Arrange
    let mut history = SearchHistory::new();
    history.remember_selected(&NodeKey::from("of the full tree"));
    let in_the_full_tree = history.selected().cloned();
    history.record_search(query("customer"));
    history.record_home();
    history.record_search(query("customer"));

    // Act
    history.remember_selected(&NodeKey::from("first"));
    history.remember_selected(&NodeKey::from("second"));

    // Assert
    let remembered = history.selected().cloned();
    history.go(SearchHistoryDirection::Back);
    assert_eq!((in_the_full_tree, remembered), (None, Some(NodeKey::from("second"))));
    assert_eq!(history.selected(), None);
    assert_eq!(history.neighbor(SearchHistoryDirection::Forward), Some(&search("customer", Some("second"))));
    assert_eq!(history.neighbor(SearchHistoryDirection::Back), Some(&search("customer", None)));
}

/// Covers SESEARCH-081.
#[test]
fn to_json_when_called_should_name_the_kind_of_the_place_and_the_text_of_a_search() {
    // Act
    let states = [SearchPlace::FullTree, search(" Customer ", Some("key"))].map(|place| place.to_json());

    // Assert
    assert_eq!(states, [json!({ "kind": "fullTree" }), json!({ "kind": "search", "text": "Customer" })]);
}
