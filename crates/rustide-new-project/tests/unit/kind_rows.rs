//! Unit tests for [`KindRows`].

use std::sync::Arc;

use rustide_host_protocol::OfferedProjectKind;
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
        let found = rows.find(&KindName { kind: kind.to_owned(), language: language.map(str::to_owned), group: None });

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

/// Covers NEWPROJ-117: with a group only the kind of that group is found, without one the first that has the name, and both are known to have a double.
#[test]
fn find_when_two_kinds_share_a_name_should_tell_them_apart_by_the_group() {
    // Arrange
    let own = OfferedProjectKind { group: "Own".to_owned(), short_names: vec!["water".to_owned(), "CONSOLE".to_owned()], ..offered_kind("water", Some("C#")) };
    let rows = KindRows::new(&[offered_kind("console", Some("C#")), own, offered_kind("console", Some("F#"))]);
    let cases = [(None, Some(0)), (Some("Own"), Some(1)), (Some("River.console"), Some(0)), (Some("Gone"), None)];

    for (group, expected) in cases {
        // Act
        let found = rows.find(&KindName { kind: "console".to_owned(), language: Some("C#".to_owned()), group: group.map(str::to_owned) });

        // Assert
        assert_eq!(found, expected, "case: {group:?}");
    }
    assert_eq!(rows.shown_rows().map(|row| row.has_double).collect::<Vec<_>>(), [true, true, false]);
}

/// Covers NEWPROJ-112: the rows of the kinds used last keep their order, and two names of one kind are one row.
#[test]
fn only_when_two_names_mean_one_kind_should_have_it_once() {
    // Arrange
    let rows = rows();
    let name = |kind: &str, group: Option<&str>| KindName { kind: kind.to_owned(), language: None, group: group.map(str::to_owned) };

    // Act
    let only = rows.only(&[name("river", None), name("river", Some("River.river")), name("brook", None)]);

    // Assert
    assert_eq!((only.row_count(), only.key_at(0), only.position(2), only.position(0)), (1, Some(2), Some(0), None));
}
