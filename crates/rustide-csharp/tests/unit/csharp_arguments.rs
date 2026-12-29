//! Unit tests for [`argument_place`].

use proptest::prelude::*;
use rustide_editor::{ArgumentName, ArgumentPlace, ArgumentSign};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::{MAXIMUM_LENGTH, argument_place};

/// Returns the place of the caret, which `|` marks in `marked`, in the call whose bracket is the first one that `opening` names.
fn place_in(marked: &str, opening: char) -> Option<ArgumentPlace> {
    let caret = marked.find('|').expect("the test marks the caret");
    let text = marked.replacen('|', "", 1);
    let open = text.find(opening).expect("the test has a bracket");
    argument_place(&TextSnapshot::new(&text, TextVersion::new(1)), ByteOffset::new(open), ByteOffset::new(caret))
}

/// Covers PARAMINFO-007: each case with the index of the argument and how many there are.
#[test]
fn argument_place_when_the_caret_is_between_the_brackets_should_count_the_arguments() {
    // Arrange
    let cases = [
        ("nothing yet", "Add(|)", 0, 0),
        ("blanks only", "Add( | )", 0, 0),
        ("a comment only", "Add(/* a, b */|)", 0, 0),
        ("the first", "Add(a|, b)", 0, 2),
        ("before a comma", "Add(a|, b)", 0, 2),
        ("behind a comma", "Add(a,| b)", 1, 2),
        ("behind the last comma", "Add(a, |)", 1, 2),
        ("a string with commas", r#"Add("a, b", |c)"#, 1, 2),
        ("in a string", r#"Add(1, "a, |b")"#, 1, 2),
        ("a string with a quote", r#"Add("a\", b", |c)"#, 1, 2),
        ("a verbatim string", r#"Add(@"a\", |c)"#, 1, 2),
        ("a verbatim string with quotes", r#"Add(@"a"", b", |c)"#, 1, 2),
        ("an interpolated string", r#"Add($"{F(a, b)}, {"x, y"}", |c)"#, 1, 2),
        ("written braces", r#"Add($"{{, ", |c)"#, 1, 2),
        ("a raw string", r#"Add("""a", b""", |c)"#, 1, 2),
        ("a raw string with holes", r#"Add($$"""{a, {{F(",", b)}} """, |c)"#, 1, 2),
        ("an empty string", r#"Add("", |c)"#, 1, 2),
        ("a character", "Add(',', |c)", 1, 2),
        ("a quote as a character", r"Add('\'', |c)", 1, 2),
        ("a comment to the end of the line", "Add(a, // b, c)\n |c)", 1, 2),
        ("an inner call", "Add(F(a, b), |c)", 1, 2),
        ("in an inner call", "Add(F(a, |b), c)", 0, 2),
        ("an index", "Add(a[1, 2], |c)", 1, 2),
        ("a list", "Add([1, 2, 3], |c)", 1, 2),
        ("an initializer", "Add(new Box { A = 1, B = 2 }, |c)", 1, 2),
        ("in an initializer", "Add(new Box { A = 1, B = |2 }, c)", 0, 2),
        ("a generic type", "Add(new Map<int, List<string>>(), |c)", 1, 2),
        ("a type with a tuple", "Add(new List<(int, string)>(), |c)", 1, 2),
        ("comparisons", "Add(a < b, c > d, |e)", 2, 3),
        ("a function with an expression", "Add((x, y) => x + y, |c)", 1, 2),
        ("behind a function with statements", "Add(() => { F(1, 2); G(); }, |c)", 1, 2),
        ("behind a function without a name", "Add(delegate (int x, int y) { return; }, |c)", 1, 2),
        ("a choice of values", "Add(x switch { 1 => a, _ => b }, |c)", 1, 2),
        ("a bracket that was left open", "Add(a[1, |c)", 0, 1),
    ];

    for (case, marked, index, count) in cases {
        // Act
        let place = place_in(marked, '(');

        // Assert
        assert_eq!(place.map(|found| (found.index, found.names.len())), Some((index, count)), "case: {case}");
    }
}

/// Covers PARAMINFO-003 and PARAMINFO-014: no place outside of the brackets or in a block of statements in them.
#[test]
fn argument_place_when_the_caret_is_not_in_the_call_should_return_none() {
    // Arrange
    let cases = [
        ("before the bracket", "Add|(a)"),
        ("behind the closing bracket", "Add(a)|"),
        ("far behind", "Add(a); F(b|)"),
        ("behind the end of the statement", "Add(a;\n b|"),
        ("behind another bracket", "Add(a] |"),
        ("in a function's statements", "Add(() => { F(|); })"),
        ("in a function without a name", "Add(delegate { | })"),
    ];

    for (case, marked) in cases {
        // Act
        let place = place_in(marked, '(');

        // Assert
        assert_eq!(place, None, "case: {case}");
    }
}

/// Covers PARAMINFO-001: the code below an open bracket is no argument of it.
#[test]
fn argument_place_when_the_bracket_is_open_should_count_up_to_the_caret() {
    // Arrange
    let cases = [
        ("nothing behind the caret", "Add(|", 0, 0),
        ("code below", "Add(|\n var x = F(1, 2);", 0, 0),
        ("the end of the block", "Add(a, |\n}", 1, 2),
        ("a string that was left open", "Add(\"a, |\n F(b);", 0, 1),
    ];

    for (case, marked, index, count) in cases {
        // Act
        let place = place_in(marked, '(');

        // Assert
        assert_eq!(place.map(|found| (found.index, found.names.len())), Some((index, count)), "case: {case}");
    }
}

/// Covers PARAMINFO-007 and PARAMINFO-015.
#[test]
fn argument_place_when_arguments_have_names_should_return_them() {
    // Arrange
    let named = |text: &str, sign| Some(ArgumentName { text: text.to_owned(), sign });
    let cases = [
        ("named", "Add(count: 1, name : |)", vec![named("count", ArgumentSign::Colon), named("name", ArgumentSign::Colon)]),
        ("a name like a keyword", "Add(@class: |1)", vec![named("class", ArgumentSign::Colon)]),
        ("a property", "Note(1, Author = |2)", vec![None, named("Author", ArgumentSign::Equals)]),
        ("comparison", "Add(a == b|)", vec![None]),
        ("function", "Add(a => b|)", vec![None]),
        ("choice", "Add(a ? b : c|)", vec![None]),
        ("another namespace", "Add(global::A.B|)", vec![None]),
        ("a name in an inner call", "Add(F(count: 1)|)", vec![None]),
    ];

    for (case, marked, names) in cases {
        // Act
        let place = place_in(marked, '(');

        // Assert
        assert_eq!(place.map(|found| found.names), Some(names), "case: {case}");
    }
}

/// Covers PARAMINFO-001: the brackets of an indexer and of a generic type.
#[test]
fn argument_place_when_another_bracket_opens_the_call_should_count_the_same_way() {
    // Arrange
    let cases = [
        ("indexer", "basket[a, |b]", '[', Some((1, 2))),
        ("behind an indexer", "basket[a]|", '[', None),
        ("types", "Map<int, |>", '<', Some((1, 2))),
        ("types in types", "Map<List<int>, |>", '<', Some((1, 2))),
        ("behind the types", "Map<int>|", '<', None),
        ("open types", "Map<|\n", '<', Some((0, 0))),
    ];

    for (case, marked, opening, expected) in cases {
        // Act
        let place = place_in(marked, opening);

        // Assert
        assert_eq!(place.map(|found| (found.index, found.names.len())), expected, "case: {case}");
    }
}

#[test]
fn argument_place_when_no_bracket_opens_there_should_return_none() {
    // Arrange
    let snapshot = TextSnapshot::new("Add(a)", TextVersion::new(1));

    for open in [0, 4, 5, 6, 100] {
        // Act
        let place = argument_place(&snapshot, ByteOffset::new(open), ByteOffset::new(101));

        // Assert
        assert_eq!(place, None, "offset: {open}");
    }
}

/// Covers PARAMINFO-012: a text without an end is not read to the end for each key.
#[test]
fn argument_place_when_the_call_is_longer_than_any_should_give_up() {
    // Arrange
    let text = format!("Add({}", "a, ".repeat(MAXIMUM_LENGTH));
    let snapshot = TextSnapshot::new(&text, TextVersion::new(1));

    // Act
    let near = argument_place(&snapshot, ByteOffset::new(3), ByteOffset::new(10));
    let far = argument_place(&snapshot, ByteOffset::new(3), ByteOffset::new(text.len()));

    // Assert
    assert_eq!(near.map(|found| found.index), Some(2));
    assert_eq!(far, None);
}

proptest! {
    /// Covers the hostile input of PARAMINFO-012: whatever stands between the brackets, the index is that of an argument there is.
    #[test]
    fn argument_place_when_given_any_text_should_return_an_argument_that_exists(
        text in "[(){}<>\\[\\]\"'$@,;:=/*#\\\\a-c \né]{0,80}",
        caret in 0_usize..100,
    ) {
        // Arrange
        let text = format!("({text}");
        prop_assume!(text.is_char_boundary(caret.min(text.len())));
        let snapshot = TextSnapshot::new(&text, TextVersion::new(1));

        // Act
        let place = argument_place(&snapshot, ByteOffset::new(0), ByteOffset::new(caret.min(text.len())));

        // Assert
        if let Some(found) = place {
            prop_assert!(found.index < found.names.len().max(1), "{found:?}");
        }
    }
}
