//! Unit tests for [`NameFilter`].

use crate::name_filter::NameFilter;

/// Covers MEMPROF-062: parts of names, their capitals, and `*` for any text.
#[test]
fn find_when_a_name_matches_should_return_what_it_has_found() {
    let cases = [
        ("", "Order", Some(vec![])),
        ("  ", "Order", Some(vec![])),
        ("SB", "StringBuilder", Some(vec![0..1, 6..7])),
        ("build", "StringBuilder", Some(vec![6..11])),
        ("ng", "StringBuilder", Some(vec![4..6])),
        (" order ", "Order[]", Some(vec![0..5])),
        ("s*er", "StringBuilder", Some(vec![0..1, 11..13])),
        ("*[]", "Order[]", Some(vec![5..7])),
        ("*", "Order", Some(vec![])),
        ("r*o", "Order", None),
        ("Orders", "Order", None),
        ("É*", "Café", Some(vec![3..5])),
        ("x", "", None),
    ];
    for (text, name, expected) in cases {
        // Act
        let found = NameFilter::new(text).find(name);

        // Assert
        assert_eq!(found, expected, "{text:?} in {name:?}");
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
