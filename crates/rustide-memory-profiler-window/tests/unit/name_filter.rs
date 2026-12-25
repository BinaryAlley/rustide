//! Unit tests for [`NameFilter`].

use crate::name_filter::NameFilter;

/// Covers MEMPROF-062: parts of names, their capitals, and `*` for any text.
#[test]
fn find_when_a_name_matches_should_return_what_it_has_found() {
    let cases = [
        ("", "Order", Some(vec![])),
        ("  ", "Order", Some(vec![])),
        ("SB", "StringBuilder", Some(vec!["S", "B"])),
        ("build", "StringBuilder", Some(vec!["Build"])),
        ("ng", "StringBuilder", Some(vec!["ng"])),
        (" order ", "Order[]", Some(vec!["Order"])),
        ("s*er", "StringBuilder", Some(vec!["S", "er"])),
        ("*[]", "Order[]", Some(vec!["[]"])),
        ("*", "Order", Some(vec![])),
        ("r*o", "Order", None),
        ("Orders", "Order", None),
        ("É*", "Café", Some(vec!["é"])),
        ("x", "", None),
    ];
    for (text, name, expected) in cases {
        // Act
        let found = NameFilter::new(text).find(name);

        // Assert
        let texts = found.map(|parts| parts.into_iter().filter_map(|part| name.get(part)).collect::<Vec<_>>());
        assert_eq!(texts, expected, "{text:?} in {name:?}");
    }
}

#[test]
fn is_empty_when_only_spaces_were_typed_should_keep_the_text() {
    // Arrange
    let filter = NameFilter::new(" ");

    // Act
    let is_empty = filter.is_empty();

    // Assert
    assert_eq!((is_empty, filter.text(), NameFilter::new("a").is_empty()), (true, " ", false));
}
