//! Unit tests for [`KindFilters`] and [`KindFilter`].

use serde_json::json;

use crate::{
    fixtures::offered_kind,
    kind_filters::{KindFilter, KindFilters},
    kind_row::KindRow,
};

/// Covers NEWPROJ-015: a row has to have the value of every filter that is set.
#[test]
fn lets_through_when_filters_are_set_should_need_each_value() {
    // Arrange
    let row = KindRow::new(&offered_kind("wpf", Some("C#")));
    let cases = [
        (vec![], true),
        (vec![(KindFilter::Language, "C#"), (KindFilter::Platform, "Windows"), (KindFilter::ProjectType, "Common")], true),
        (vec![(KindFilter::Language, "C#"), (KindFilter::Platform, "Linux")], false),
        (vec![(KindFilter::ProjectType, "Water")], false),
    ];

    for (values, expected) in cases {
        let mut filters = KindFilters::none();
        for (filter, value) in &values {
            filters.set(*filter, Some((*value).to_owned()));
        }

        // Act
        let is_let_through = filters.lets_through(&row);

        // Assert
        assert_eq!(is_let_through, expected, "case: {values:?}");
    }
}

/// Covers NEWPROJ-019: the filters are kept in the settings file, where a missing or an unknown field does no harm.
#[test]
fn filters_when_they_are_kept_should_be_read_as_they_were() {
    // Arrange
    let mut filters = KindFilters::none();
    filters.set(KindFilter::ProjectType, Some("Water".to_owned()));

    // Act
    let written = serde_json::to_value(&filters).expect("they are plain data");
    let read: KindFilters = serde_json::from_value(json!({ "projectType": "Water", "color": 3 })).expect("what is unknown is left out");

    // Assert
    assert_eq!(written, json!({ "language": null, "platform": null, "projectType": "Water" }));
    assert_eq!(read, filters);
}

/// Covers NEWPROJ-015: commands find each filter by its word, and no other word is one.
#[test]
fn of_word_when_a_word_is_given_should_find_its_filter() {
    assert!(KindFilter::ALL.into_iter().all(|filter| KindFilter::of_word(filter.word()) == Some(filter)));
    assert_eq!(KindFilter::of_word("color"), None);
}

/// Covers NEWPROJ-118: only the language that the .NET SDK writes short is written out.
#[test]
fn text_of_when_the_language_is_written_short_should_write_it_out() {
    let cases = [
        (KindFilter::Language, "VB", "Visual Basic"),
        (KindFilter::Language, "C#", "C#"),
        (KindFilter::Platform, "Linux", "Linux"),
        (KindFilter::ProjectType, "VB", "VB"),
    ];
    for (filter, value, expected) in cases {
        // Act
        let text = filter.text_of(value);

        // Assert
        assert_eq!(text, expected, "case: {filter:?} {value}");
    }
}
