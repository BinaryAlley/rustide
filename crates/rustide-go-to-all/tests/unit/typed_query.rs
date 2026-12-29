//! Unit tests for [`TypedQuery`].

use super::{LinePlace, TypedQuery};
use crate::search_filter::SearchFilter;

/// Covers GOTOALL-006, GOTOALL-024 and GOTOALL-025.
#[test]
fn of_when_the_text_begins_with_a_prefix_should_take_the_filter_and_the_rest() {
    let cases = [
        ("basket", None, "basket"),
        ("f:basket", Some(SearchFilter::Files), "basket"),
        ("T:Basket", Some(SearchFilter::Types), "Basket"),
        ("m:", Some(SearchFilter::Members), ""),
        ("x: two words", Some(SearchFilter::Text), " two words"),
        ("r:basket", Some(SearchFilter::RecentFiles), "basket"),
        ("S:Basket", Some(SearchFilter::Symbols), "Basket"),
        ("xf:basket", None, "xf:basket"),
        ("\u{e9}:a", None, "\u{e9}:a"),
        ("", None, ""),
    ];
    for (typed, filter, text) in cases {
        // Act
        let query = TypedQuery::of(typed);

        // Assert
        assert_eq!((query.filter, query.text.as_str()), (filter, text), "{typed:?}");
        assert_eq!(typed.get(query.text_start()..), Some(text), "{typed:?}");
        assert!(TypedQuery::typed(query.filter, &query.text).eq_ignore_ascii_case(typed), "{typed:?}");
    }
}

/// Covers GOTOALL-024 and GOTOALL-025: symbols are types and members, and recent files are nothing that the other filters stand for.
#[test]
fn wants_when_a_filter_is_on_should_be_so_for_what_it_stands_for() {
    let kinds = [SearchFilter::Files, SearchFilter::Types, SearchFilter::Members, SearchFilter::Text];
    let cases = [
        ("a", [true; 4]),
        ("t:a", [false, true, false, false]),
        ("s:a", [false, true, true, false]),
        ("r:a", [false; 4]),
        ("x:a", [false, false, false, true]),
    ];
    for (typed, expected) in cases {
        // Act
        let query = TypedQuery::of(typed);

        // Assert
        assert_eq!(kinds.map(|kind| query.wants(kind)), expected, "{typed}");
    }
}

/// Covers GOTOALL-005: white space alone looks for nothing, except for lines of text.
#[test]
fn is_empty_when_there_is_only_white_space_should_be_so_except_for_text() {
    for (typed, is_empty) in [("", true), ("  ", true), ("t: ", true), ("x:", true), ("x: ", false), ("a", false)] {
        // Act
        let query = TypedQuery::of(typed);

        // Assert
        assert_eq!(query.is_empty(), is_empty, "{typed:?}");
    }
}

/// Covers GOTOALL-009.
#[test]
fn line_place_when_the_text_names_a_line_should_return_it() {
    let place = |file: &str, line, column| Some(LinePlace { file: file.to_owned(), line, column });
    let cases = [
        (":20", place("", 20, None)),
        ("program:20", place("program", 20, None)),
        ("f:program.cs:7", place("program.cs", 7, None)),
        ("basket(12,5)", place("basket", 12, Some(5))),
        ("basket.cs(12)", place("basket.cs", 12, None)),
        ("basket ( 12 , 5 )", place("basket", 12, Some(5))),
        ("a:99999999999999999999", place("a", u32::MAX, None)),
        ("t:program:20", None),
        ("x::20", None),
        ("r:program:20", None),
        ("s:program:20", None),
        ("program", None),
        ("program:", None),
        ("program:0", None),
        ("program:-1", None),
        ("program:x", None),
        ("Add(int)", None),
        ("Add(1,int)", None),
        ("Add()", None),
        (")", None),
    ];
    for (typed, expected) in cases {
        // Act
        let found = TypedQuery::of(typed).line_place();

        // Assert
        assert_eq!(found, expected, "{typed:?}");
    }
}
