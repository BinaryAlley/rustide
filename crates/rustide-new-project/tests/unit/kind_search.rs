//! Unit tests for [`KindSearch`].

use crate::kind_search::KindSearch;

/// Covers NEWPROJ-014: all words have to be there, each in any of the texts, at any place and in any letter case.
#[test]
fn is_found_in_when_words_are_searched_should_need_all_of_them() {
    // Arrange
    let texts = ["Class Library", "Code for others", "C#"];
    let cases = [("", true), ("class lib", true), ("LIB c# code", true), ("class river", false), (".*", false), ("rary ass", true)];

    for (text, expected) in cases {
        // Act
        let is_found = KindSearch::new(text).is_found_in(&texts);

        // Assert
        assert_eq!(is_found, expected, "case: {text}");
    }
}

/// Covers NEWPROJ-014: the parts that are marked come in their order, touch nowhere, and are whole characters also where a letter has another length in the
/// other case.
#[test]
fn parts_of_when_words_overlap_should_join_them() {
    // Arrange
    let cases: [(&str, &str, &[&str]); 5] = [
        ("lib class", "Class Library", &["Class", "Lib"]),
        ("ibra lib", "Class Library", &["Libra"]),
        ("a", "Banana", &["a", "a", "a"]),
        ("river", "Class Library", &[]),
        ("straße", "Die STRAßE", &["STRAßE"]),
    ];

    for (text, searched, expected) in cases {
        // Act
        let parts = KindSearch::new(text).parts_of(searched);

        // Assert
        let found: Vec<&str> = parts.into_iter().filter_map(|part| searched.get(part)).collect();
        assert_eq!(found, expected, "case: {text}");
    }
}

/// A whole page that somebody pastes is no reason to wait: only the first words count.
#[test]
fn new_when_there_are_very_many_words_should_look_for_the_first_ones() {
    // Arrange
    let text = format!("{}river", "class ".repeat(5_000));

    // Act
    let search = KindSearch::new(&text);

    // Assert
    assert!(search.is_found_in(&["Class Library"]));
    assert_eq!(search.text(), text);
}
