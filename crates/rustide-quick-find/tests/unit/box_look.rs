//! Unit tests for what the box says about the number of matches (QUICKFIND-013).

use rustide_commands::Guarded;
use rustide_text_search::TextQuery;

use super::{BoxLook, MatchNumber};
use crate::{box_place::BoxPlace, search_step::StepDirection};

/// Returns the query for `text` without options.
fn query_for(text: &str) -> Guarded<TextQuery> {
    Guarded::open(TextQuery { text: text.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false })
}

/// Returns the look of a box with a text and the number `number`.
fn look_with(number: Option<MatchNumber>) -> BoxLook {
    BoxLook {
        query: query_for("cart"),
        error: None,
        number,
        place: BoxPlace::CurrentDocument,
        place_label: "Current document".into(),
        is_nowhere: false,
        is_searching: false,
        takes_long: false,
        direction: StepDirection::Next,
    }
}

#[test]
fn number_text_when_the_matches_are_counted_should_say_how_many_and_which() {
    // Arrange
    let number = |selected, count, is_complete| Some(MatchNumber { selected, count, is_complete });
    let cases = [
        (None, "..."),
        (number(None, 0, true), "No matches"),
        (number(None, 1, true), "1 match"),
        (number(Some(1), 1, true), "1 of 1"),
        (number(None, 17, true), "17 matches"),
        (number(Some(3), 17, true), "3 of 17"),
        (number(Some(1_234), 12_345, true), "1,234 of 12,345"),
        (number(None, 999, true), "999 matches"),
        (number(None, 1_000_000, false), "1,000,000+ matches"),
    ];

    for (counted, expected) in cases {
        // Act
        let text = look_with(counted).number_text();

        // Assert
        assert_eq!(text, expected);
    }
}

/// Covers QUICKFIND-035: where a wider place is searched, no match here says nothing about the others until a command found none anywhere.
#[test]
fn number_text_when_the_document_has_no_match_should_say_where_there_are_none() {
    for (place, is_nowhere, count, expected) in [
        (BoxPlace::EntireSolution, false, 0, "No matches in this document"),
        (BoxPlace::EntireSolution, true, 0, "No matches"),
        (BoxPlace::EntireSolution, false, 2, "2 matches"),
        (BoxPlace::CurrentDocument, false, 0, "No matches"),
    ] {
        // Arrange
        let look = BoxLook { place, is_nowhere, ..look_with(Some(MatchNumber { selected: None, count, is_complete: true })) };

        // Act
        let text = look.number_text();

        // Assert
        assert_eq!(text, expected, "{look:?}");
    }
}

#[test]
fn number_text_when_nothing_can_be_looked_for_should_be_empty() {
    // Arrange
    let without_text = BoxLook { query: query_for(""), ..look_with(None) };
    let with_error = BoxLook { error: Some("It is wrong.".to_owned()), ..look_with(None) };

    for look in [without_text, with_error] {
        // Act
        let text = look.number_text();

        // Assert
        assert_eq!(text, "", "{look:?}");
    }
}

/// Covers QUICKFIND-013: the text is wrong only once it is known that there is no match where it is looked for, or when the expression is wrong.
#[test]
fn is_wrong_when_the_number_is_known_should_tell_whether_nothing_is_found() {
    let number = |count, is_complete| Some(MatchNumber { selected: None, count, is_complete });
    let document = BoxPlace::CurrentDocument;
    for (text, error, counted, place, expected) in [
        ("cart", None, number(0, true), document, true),
        ("cart", None, number(0, false), document, false),
        ("cart", None, None, document, false),
        ("cart", None, number(1, true), document, false),
        ("", None, number(0, true), document, false),
        ("cart", None, number(0, true), BoxPlace::EntireSolution, false),
        ("(cart", Some("It is wrong."), number(0, true), BoxPlace::EntireSolution, true),
    ] {
        // Arrange
        let look = BoxLook { query: query_for(text), error: error.map(str::to_owned), place, ..look_with(counted) };

        // Act
        let is_wrong = look.is_wrong();

        // Assert
        assert_eq!(is_wrong, expected, "{look:?}");
    }
}
