//! Unit tests for the names that stand in statements.

use std::{collections::HashSet, ops::Range};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::{names_in, names_of_statements};

/// Returns `names` as a set.
fn set(names: &[&str]) -> HashSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Covers VARIABLES-064: words count, also with letters of other languages and behind an at sign, and the names of members and numbers do not.
#[test]
fn names_in_when_given_code_should_return_the_words_that_are_no_members() {
    // Arrange
    let cases = [
        ("total += crate.Weight * step;", set(&["total", "crate", "step"])),
        ("this.price = a . b?.c;", set(&["this", "a"])),
        ("int größe_1 = 0x1F + 12;", set(&["int", "größe_1"])),
        ("Use(@class, $\"{name}\");", set(&["Use", "class", "name"])),
        ("Take(all[1..end]);", set(&["Take", "all", "end"])),
        ("", set(&[])),
    ];

    for (code, expected) in cases {
        // Act
        let names = names_in(code);

        // Assert
        assert_eq!(names, expected, "case: {code}");
    }
}

/// Covers VARIABLES-064: the names are those of the statement at the place and of the one before it, and a brace between them is no statement.
#[test]
fn names_of_statements_when_a_place_is_given_should_take_that_statement_and_the_one_before() {
    // Arrange
    let code = "first(); { second(); third(); }";
    let text = TextSnapshot::new(code, TextVersion::default());
    let place = |part: &str| -> Range<ByteOffset> {
        let start = code.find(part).unwrap_or_default();
        ByteOffset::new(start)..ByteOffset::new(start + part.len())
    };
    let places = [place("first();"), place("{"), place("second();"), place("third();"), place("}")];
    let cases = [("first();", set(&["first"])), ("second();", set(&["first", "second"])), ("third();", set(&["second", "third"])), ("}", set(&["third"]))];

    for (statement, expected) in cases {
        // Act
        let names = names_of_statements(&text, &places, place(statement).start);

        // Assert
        assert_eq!(names, expected, "case: {statement}");
    }
}

/// Covers VARIABLES-064: before the first statement, and without any, there are no names.
#[test]
fn names_of_statements_when_no_statement_begins_before_the_place_should_be_empty() {
    // Arrange
    let text = TextSnapshot::new("first();", TextVersion::default());
    let place = ByteOffset::new(3)..ByteOffset::new(8);

    // Act
    let (before, without_any) = (names_of_statements(&text, &[place], ByteOffset::new(0)), names_of_statements(&text, &[], ByteOffset::new(3)));

    // Assert
    assert_eq!((before, without_any), (set(&[]), set(&[])));
}
