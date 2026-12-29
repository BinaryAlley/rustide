//! Unit tests for [`TextSearch`].

use crate::{name_filter::NameFilter, text_search::TextSearch};

/// Returns the search for `typed`, which is ready.
fn search_for(typed: &str, is_expression: bool) -> TextSearch {
    let mut search = TextSearch { is_expression, looks_in_texts: true, ..TextSearch::default() };
    search.prepare(&NameFilter::new(typed));
    search
}

/// Covers MEMPROF-062: a text is found whatever its capitals, `*` stands for any text also over lines, and an expression for what it says.
#[test]
fn find_when_a_text_matches_should_return_what_it_has_found() {
    let cases = [
        ("HEIM", false, "geheim", Some(vec!["heim"])),
        ("e", false, "geheim", Some(vec!["e", "e"])),
        (" g*m ", false, "ge\nheim", Some(vec!["ge\nheim"])),
        ("a.c", false, "abc", None),
        ("a.c", true, "abc", Some(vec!["abc"])),
        ("^h", true, "geheim", None),
        ("x*", true, "geheim", Some(vec![])),
        ("(?-i)H", true, "geheim", None),
    ];
    for (typed, is_expression, text, expected) in cases {
        // Act
        let found = search_for(typed, is_expression).find(text);

        // Assert
        let texts = found.map(|parts| parts.into_iter().filter_map(|part| text.get(part)).collect::<Vec<_>>());
        assert_eq!(texts, expected, "{typed:?} in {text:?}");
    }
}

/// Covers MEMPROF-062: an expression that is wrong finds nothing and says why, and the same text is no problem when it is none.
#[test]
fn problem_when_the_expression_is_wrong_should_say_why() {
    // Act
    let (wrong, plain) = (search_for("(", true), search_for("(", false));

    // Assert
    assert!(wrong.problem().is_some_and(|text| !text.is_empty()));
    assert_eq!((wrong.find("("), plain.problem(), plain.find("(").is_some()), (None, None, true));
}

/// Covers MEMPROF-062: an empty box, or one with nothing but `*`, needs no search.
#[test]
fn prepare_when_nothing_was_typed_should_find_nothing_and_have_no_problem() {
    for typed in ["", " ", "*"] {
        // Act
        let search = search_for(typed, false);

        // Assert
        assert_eq!((search.find("geheim"), search.problem()), (None, None), "{typed:?}");
    }
}
