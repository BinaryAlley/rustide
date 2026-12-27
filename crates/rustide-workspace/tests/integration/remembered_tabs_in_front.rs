//! Integration tests for which [`RememberedTabs`] come back when the file has more than the limit (specs/shell/solution-folder-state.md, SOLSTATE-035).

use rustide_workspace::{RememberedTabs, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Covers SOLSTATE-035: at most 200 tabs come back, the ones in front, in whatever order the file has them. The first 200 of the file are taken before they are
/// put in order.
#[test]
fn read_when_the_file_has_the_tabs_in_another_order_should_return_those_in_front() {
    // Arrange
    let files = SolutionOnDisk::new();
    let words = json!({ "kind": "commit", "paths": {}, "names": {} });
    let tabs: Vec<Value> = (0..=200).rev().map(|index| json!({ "words": words, "index": index })).collect();
    files.remember("tabs.json", json!({ "kind": "open-tabs", "format": 1, "tabs": tabs }).to_string().as_bytes());

    // Act
    let read = RememberedTabs::read(&files.state_folder()).unwrap_or_default().tabs;

    // Assert
    let places: Vec<usize> = read.iter().map(|tab| tab.index).collect();
    assert_eq!(places, (0..200).collect::<Vec<_>>());
}
