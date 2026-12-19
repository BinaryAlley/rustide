//! Integration tests for [`SearchOption`].

use std::collections::BTreeSet;

use rustide_text_search::SearchOption;

/// Covers FINDFILES-003: commands, states and windows tell the options apart.
#[test]
fn name_and_label_when_asked_for_every_option_should_differ() {
    // Act
    let names: BTreeSet<&str> = SearchOption::ALL.into_iter().map(SearchOption::name).collect();
    let labels: BTreeSet<&str> = SearchOption::ALL.into_iter().map(SearchOption::label).collect();

    // Assert
    assert_eq!((names.len(), labels.len()), (SearchOption::ALL.len(), SearchOption::ALL.len()), "{names:?}, {labels:?}");
    assert!(names.union(&labels).all(|text| !text.is_empty()));
}
