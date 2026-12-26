//! Unit tests for [`KindRows`].

use std::sync::Arc;

use rustide_user_interface::ListRows as _;

use crate::{
    fixtures::offered_kind,
    kind_filters::{KindFilter, KindFilters},
    kind_name::KindName,
    kind_rows::KindRows,
    kind_search::KindSearch,
};

/// Returns the rows of a console program in two languages and of a river.
fn rows() -> KindRows {
    KindRows::new(&[offered_kind("console", Some("F#")), offered_kind("console", Some("C#")), offered_kind("river", None)])
}

/// Covers NEWPROJ-014 and NEWPROJ-015: only what is found and let through is shown, and a row keeps its key.
#[test]
fn show_when_search_and_filters_are_set_should_keep_the_keys() {
    // Arrange
    let mut rows = rows();
    let mut filters = KindFilters::none();
    filters.set(KindFilter::Language, Some("C#".to_owned()));

    // Act
    rows.show(&Arc::new(KindSearch::new("terminal")), &filters);

    // Assert
    assert_eq!((rows.row_count(), rows.key_at(0), rows.key_at(1)), (1, Some(1), None));
    assert_eq!((rows.position(1), rows.position(0)), (Some(0), None));
    assert_eq!(rows.row_at(0).and_then(|row| row.name.language.as_deref()), Some("C#"));
    assert_eq!(rows.shown_rows().count(), 1);
    assert_eq!(rows.search().text(), "terminal");
    assert!(!rows.has_none() && KindRows::default().has_none());
}

/// Covers NEWPROJ-058: a kind is found by its name and its language, also while it is not shown.
#[test]
fn find_when_a_kind_is_named_should_need_both_its_name_and_its_language() {
    // Arrange
    let mut rows = rows();
    rows.show(&Arc::new(KindSearch::new("nowhere")), &KindFilters::none());
    let cases = [("Console", Some("c#"), Some(1)), ("console", None, None), ("river", None, Some(2)), ("river", Some("C#"), None), ("brook", None, None)];

    for (kind, language, expected) in cases {
        // Act
        let found = rows.find(&KindName { kind: kind.to_owned(), language: language.map(str::to_owned) });

        // Assert
        assert_eq!(found, expected, "case: {kind} {language:?}");
    }
}

/// Covers NEWPROJ-015: the values are those of all kinds, once each and by name, whatever is shown.
#[test]
fn values_when_kinds_share_them_should_have_each_once() {
    // Arrange
    let rows = rows();

    // Act
    let values = KindFilter::ALL.map(|filter| rows.values(filter));

    // Assert
    assert_eq!(values, [vec!["C#", "F#"], vec!["Linux", "macOS", "Windows"], vec!["Common"]]);
}
