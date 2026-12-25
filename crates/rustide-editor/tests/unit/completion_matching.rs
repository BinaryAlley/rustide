//! Unit tests for matching a typed word with the names of completion items.

use super::{MatchQuality, match_name, matched_parts};

/// Covers MEMPROF-062: other lists of names find what the completion list finds.
#[test]
fn matched_parts_when_a_word_matches_should_return_only_where() {
    // Arrange
    let name = "StringBuilder";
    let cases = [("SB", Some(vec!["S", "B"])), ("string", Some(vec!["String"])), ("uil", Some(vec!["uil"])), ("ui", None), ("", None)];

    for (word, expected) in cases {
        // Act
        let parts = matched_parts(word, name);

        // Assert
        let texts = parts.map(|found| found.into_iter().filter_map(|part| name.get(part)).collect::<Vec<_>>());
        assert_eq!(texts, expected, "{word}");
    }
}

/// Covers COMPLETION-040: the letters may be any of the starts, but trying every choice of them would take longer than anyone waits.
#[test]
fn match_name_when_a_name_has_many_equal_parts_should_try_each_place_once() {
    // Arrange
    let name = "a_".repeat(60);
    let cases = [("one letter that no part has", format!("{}b", "a".repeat(15)), false), ("only letters that parts have", "a".repeat(60), true)];

    for (case, word, matches) in cases {
        // Act
        let found = match_name(&word, &name);

        // Assert
        let expected = matches.then(|| (MatchQuality::WordStarts, (0..60).map(|part| 2 * part..2 * part + 1).collect::<Vec<_>>()));
        assert_eq!(found, expected, "case: {case}");
    }
}

/// Covers COMPLETION-040: a part that took too many letters gives some of them back, also when an earlier choice failed at the same letter.
#[test]
fn match_name_when_the_first_choice_of_parts_fails_should_find_another() {
    // Arrange
    let cases = [
        ("fewer letters of a part", "abc", "AbBc", Some(vec![0..1, 2..4])),
        ("a later part", "xab", "XAcAb", Some(vec![0..1, 3..5])),
        ("no choice", "xabd", "XAcAb", None),
    ];

    for (case, word, name, expected) in cases {
        // Act
        let found = match_name(word, name);

        // Assert
        assert_eq!(found, expected.map(|ranges| (MatchQuality::WordStarts, ranges)), "case: {case}");
    }
}
