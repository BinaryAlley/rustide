//! Unit tests for [`SearchQuery`].

use std::ops::Range;

use proptest::prelude::*;
use rustide_text::ByteOffset;

use crate::SearchQuery;

/// Returns `name` with square brackets around each of `ranges`, as `[Cust]omer.cs`, or `None` when a range is empty, out of order or not on character
/// boundaries.
fn marked(name: &str, ranges: &[Range<ByteOffset>]) -> Option<String> {
    let mut text = String::new();
    let mut position = 0;
    for range in ranges {
        let (start, end) = (range.start.get(), range.end.get());
        let highlighted = name.get(start..end).filter(|highlighted| !highlighted.is_empty())?;
        text.push_str(name.get(position..start)?);
        text.push('[');
        text.push_str(highlighted);
        text.push(']');
        position = end;
    }
    text.push_str(name.get(position..)?);
    Some(text)
}

/// Returns how the name `name` is shown when searching for `text`: with its highlighted parts in brackets, or `None` when it does not match. Highlights that
/// are out of order, empty or inside a character are named in place of the name.
fn shown(text: &str, name: &str) -> Option<String> {
    let Some(query) = SearchQuery::parse(text) else { return Some(format!("{text:?} searches for nothing")) };
    query.find_in(name).map(|ranges| marked(name, &ranges).unwrap_or_else(|| format!("invalid highlights: {ranges:?}")))
}

/// Covers SESEARCH-031: white space at the ends is ignored, and text that is only white space asks for nothing.
#[test]
fn parse_when_text_has_white_space_at_its_ends_should_ignore_it() {
    // Arrange
    let cases = [
        ("nothing", "", None),
        ("a space", " ", None),
        ("several kinds of white space", " \t\r\n\u{a0}\u{3000}", None),
        ("one character", "c", Some("c")),
        ("white space at both ends", "  customer order\t", Some("customer order")),
        ("wide white space at the ends", "\u{3000}customer\u{a0}", Some("customer")),
        ("white space in quotes", "\" \"", Some("\" \"")),
    ];

    for (case, text, expected) in cases {
        // Act
        let query = SearchQuery::parse(text);

        // Assert
        assert_eq!(query.as_ref().map(SearchQuery::text), expected, "case: {case}");
    }
}

/// Covers SESEARCH-032: two texts that differ only in white space at the ends are the same search.
#[test]
fn eq_when_texts_differ_only_at_their_ends_should_be_the_same_query() {
    // Arrange
    let query = SearchQuery::parse("customer");

    // Act
    let with_white_space = SearchQuery::parse(" customer ");

    // Assert
    assert_eq!(query, with_white_space);
    assert_ne!(query, SearchQuery::parse("Customer"), "letter case makes a difference");
}

/// Covers SESEARCH-035 and SESEARCH-043.
#[test]
fn find_in_when_a_name_contains_the_text_anywhere_should_highlight_it() {
    // Arrange
    let cases = [
        ("at the start", "customer", "CustomerOrder.cs", Some("[Customer]Order.cs")),
        ("in the middle", "customer", "MyCustomerHelper.cs", Some("My[Customer]Helper.cs")),
        ("in the middle of words", "customer", "Big Customer Notes.txt", Some("Big [Customer] Notes.txt")),
        ("at the end", "order.cs", "CustomerOrder.cs", Some("Customer[Order.cs]")),
        ("the whole name", "customer.cs", "Customer.cs", Some("[Customer.cs]")),
        ("the extension", ".json", "appsettings.Development.json", Some("appsettings.Development[.json]")),
        ("a project has no extension", "csproj", "Sample.App", None),
        ("a part of the solution's row", "3 of 3", "Solution 'SampleSolution' (3 of 3 projects)", Some("Solution 'SampleSolution' ([3 of 3] projects)")),
        ("a package's version", "(1.2", "Sample.Package (1.2.0)", Some("Sample.Package [(1.2].0)")),
        ("longer than the name", "customer.cs.backup", "Customer.cs", None),
        ("not in the name", "invoice", "Customer.cs", None),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-035: folder paths are not matched, and no character stands for others.
#[test]
fn find_in_when_text_is_a_path_or_a_pattern_should_take_every_character_as_itself() {
    // Arrange
    let cases = [
        ("a path", "models\\cust", "Customer.cs", None),
        ("a path with a slash", "models/cust", "Customer.cs", None),
        ("a folder and a file", "models customer", "Customer.cs", None),
        ("a star", "*.json", "customer.json", None),
        ("a star alone", "*", "customer.json", None),
        ("a question mark", "custome?", "customer.json", None),
        ("a semicolon", "customer;order", "CustomerOrder.cs", None),
        ("a semicolon in the name", "a;b", "a;b.txt", Some("[a;b].txt")),
        ("a star in the name", "*.j", "all*.json", Some("all[*.j]son")),
        ("characters that other patterns use", "c.s", "cas.txt", None),
        ("brackets", "(x86)", "Tools (x86).txt", Some("Tools [(x86)].txt")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-037.
#[test]
fn find_in_when_text_has_a_capital_letter_should_match_letter_case_exactly() {
    // Arrange
    let cases = [
        ("no capital, another case", "customer", "Customer.cs", Some("[Customer].cs")),
        ("no capital, the same case", "customer", "customer.json", Some("[customer].json")),
        ("no capital, all capitals", "customer", "CUSTOMERUPPER.txt", Some("[CUSTOMER]UPPER.txt")),
        ("a capital, the same case", "Customer", "Customer.cs", Some("[Customer].cs")),
        ("a capital, small letters", "Customer", "customer.json", None),
        ("a capital, all capitals", "Customer", "CUSTOMERUPPER.txt", None),
        ("a capital in another place", "cUstomer", "Customer.cs", None),
        ("a capital makes every word exact", "customer Order", "CustomerOrder.cs", None),
        ("capitals in every word", "Order Customer", "CustomerOrder.cs", Some("CustomerOrder.cs")),
        ("no letters at all", "1.2", "Sample.Package (1.2.0)", Some("Sample.Package ([1.2].0)")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-038 and SESEARCH-044.
#[test]
fn find_in_when_text_has_several_words_should_need_all_of_them_in_any_order() {
    // Arrange
    let cases = [
        ("two words", "customer order", "CustomerOrder.cs", Some("CustomerOrder.cs")),
        ("the other order", "order customer", "CustomerOrder.cs", Some("CustomerOrder.cs")),
        ("words of the name in the other order", "notes big", "Big Customer Notes.txt", Some("Big Customer Notes.txt")),
        ("much white space between words", "order \t  customer", "CustomerOrder.cs", Some("CustomerOrder.cs")),
        ("one word missing", "customer invoice", "CustomerOrder.cs", None),
        ("the text as a whole", "big cust", "Big Customer Notes.txt", Some("[Big Cust]omer Notes.txt")),
        ("three words", "txt notes big", "Big Customer Notes.txt", Some("Big Customer Notes.txt")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-038 and SESEARCH-044.
#[test]
fn find_in_when_text_has_double_quotes_should_take_what_they_enclose_as_one_word() {
    // Arrange
    let cases = [
        ("a phrase", "\"big customer\"", "Big Customer Notes.txt", Some("Big Customer Notes.txt")),
        ("a phrase in another order", "\"customer big\"", "Big Customer Notes.txt", None),
        ("a phrase and a word", "notes \"big customer\"", "Big Customer Notes.txt", Some("Big Customer Notes.txt")),
        ("a phrase and a word that is missing", "invoice \"big customer\"", "Big Customer Notes.txt", None),
        ("two phrases", "\"er notes\" \"big cu\"", "Big Customer Notes.txt", Some("Big Customer Notes.txt")),
        ("a phrase with a capital", "\"Big customer\"", "Big Customer Notes.txt", None),
        ("white space at a phrase's end", "\"big \"", "Bigger.txt", None),
        ("a quote without a partner", "\"big", "Big Customer Notes.txt", None),
        ("a quote without a partner, in the name", "5\"", "Disk 5\" notes.txt", Some("Disk [5\"] notes.txt")),
        ("a third quote", "\"big customer\" \"", "Big Customer Notes.txt", None),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-039 and SESEARCH-044.
#[test]
fn find_in_when_text_is_all_capital_letters_should_also_match_the_capital_letters_of_a_name() {
    // Arrange
    let cases = [
        ("each word", "CO", "CustomerOrder.cs", Some("CustomerOrder.cs")),
        ("every capital", "MCH", "MyCustomerHelper.cs", Some("MyCustomerHelper.cs")),
        ("a capital between them", "MH", "MyCustomerHelper.cs", Some("MyCustomerHelper.cs")),
        ("a capital before them", "CH", "MyCustomerHelper.cs", Some("MyCustomerHelper.cs")),
        ("across a dot", "SL", "Sample.Library", Some("Sample.Library")),
        ("another file", "OS", "OrderService.cs", Some("OrderService.cs")),
        ("the other order", "OC", "CustomerOrder.cs", None),
        ("a capital missing", "COX", "CustomerOrder.cs", None),
        ("the same capital twice", "CC", "CustomerOrder.cs", None),
        ("one letter", "O", "CustomerOrder.cs", Some("Customer[O]rder.cs")),
        ("one letter that only a small one matches", "D", "CustomerOrder.cs", None),
        ("a small letter too", "COr", "CustomerOrder.cs", None),
        ("a small letter after the capitals", "SLibrary", "Sample.Library", None),
        ("a digit too", "CO2", "CustomerOrder2.cs", None),
        ("a dot too", "S.L", "Sample.Library", None),
        ("the capitals next to each other", "CU", "CUSTOMERUPPER.txt", Some("[CU]STOMERUPPER.txt")),
        ("the capitals apart in a name of capitals", "CP", "CUSTOMERUPPER.txt", Some("CUSTOMERUPPER.txt")),
        ("other alphabets", "\u{c9}\u{d6}", "\u{c9}tat\u{d6}l.txt", Some("\u{c9}tat\u{d6}l.txt")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-043: each occurrence is highlighted.
#[test]
fn find_in_when_a_name_contains_the_text_several_times_should_highlight_every_occurrence() {
    // Arrange
    let cases = [
        ("a letter", "e", "MyCustomerHelper.cs", Some("MyCustom[e]rH[e]lp[e]r.cs")),
        ("a letter in both cases", "s", "OrderServices.cs", Some("Order[S]ervice[s].c[s]")),
        ("a word", "an", "Banana.txt", Some("B[an][an]a.txt")),
        ("at both ends", "cs", "cs.designer.cs", Some("[cs].designer.[cs]")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        let touching = expected.map(|marks| marks.replace("][", ""));
        assert!(found.as_deref() == expected || found == touching, "case: {case}: {found:?}, where ranges that touch may be one");
    }
}

/// Covers SESEARCH-038: a quotation mark opens a phrase only at the start of a word and only with a partner and something in between.
#[test]
fn find_in_when_a_quotation_mark_does_not_open_a_phrase_should_take_it_as_itself() {
    // Arrange
    let cases = [
        ("inside a word", "a\"big b\"", "b\" x a\"big", Some("b\" x a\"big")),
        ("inside a word, taken as a phrase", "a\"big b\"", "a big b", None),
        ("without a partner", "\"big cust", "cust \"big", Some("cust \"big")),
        ("without a partner, taken as none", "\"big cust", "cust big", None),
        ("an empty pair", "\"\" big", "big \"\"", Some("big \"\"")),
        ("an empty pair, taken as nothing", "\"\" big", "big one", None),
        ("at the start of the second word", "x \"big cust\"", "big cust x", Some("big cust x")),
        ("right after a phrase", "\"big c\"ust", "ust big c", Some("ust big c")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Covers SESEARCH-043: occurrences that would overlap are taken from the left.
#[test]
fn find_in_when_occurrences_overlap_should_highlight_those_further_left() {
    // Arrange
    let cases =
        [("aa", "aaa", "[aa]a"), ("aa", "aaaaa", "[aa][aa]a"), ("aba", "ababab", "[aba]bab"), ("\u{e9}\u{e9}", "\u{c9}\u{e9}\u{c9}", "[\u{c9}\u{e9}]\u{c9}")];

    for (text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), Some(expected), "{text:?} in {name:?}");
    }
}

/// Covers SESEARCH-035, SESEARCH-037 and SESEARCH-043 for names outside ASCII: letters that change their length in bytes with their case included.
#[test]
fn find_in_when_names_are_not_ascii_should_ignore_case_and_highlight_whole_characters() {
    // Arrange
    let cases = [
        ("an accent", "\u{e9}t", "\u{c9}tat.cs", Some("[\u{c9}t]at.cs")),
        ("a capital with an accent", "\u{c9}t", "\u{e9}tat.cs", None),
        ("Greek", "\u{3b1}\u{3b2}", "My\u{391}\u{392}.cs", Some("My[\u{391}\u{392}].cs")),
        ("Chinese", "\u{5ba2}\u{6237}", "\u{65b0}\u{5ba2}\u{6237}.cs", Some("\u{65b0}[\u{5ba2}\u{6237}].cs")),
        ("after a letter that is longer in small letters", "stanbul", "\u{130}stanbul.txt", Some("\u{130}[stanbul].txt")),
        ("after a letter that is shorter in small letters", "txt", "300 \u{212a}.txt", Some("300 \u{212a}.[txt]")),
        ("after a picture", "notes", "\u{1f980}Notes.md", Some("\u{1f980}[Notes].md")),
        ("a picture", "\u{1f980}", "\u{1f980}Notes.md", Some("[\u{1f980}]Notes.md")),
        ("words", "\u{e9}t \u{df}", "Stra\u{df}e\u{c9}t.cs", Some("Stra\u{df}e\u{c9}t.cs")),
    ];

    for (case, text, name, expected) in cases {
        // Act
        let found = shown(text, name);

        // Assert
        assert_eq!(found.as_deref(), expected, "case: {case}: {text:?} in {name:?}");
    }
}

/// Returns a strategy for a name and a part of it that is not only white space.
///
/// The part is derived from the name's character boundaries, with a letter put in front of both, so every generated case is valid.
fn name_with_part() -> impl Strategy<Value = (String, String)> {
    ("\\PC{0,24}", "\\PC{0,8}", "\\PC{0,24}").prop_map(|(before, part, after)| (format!("{before}x{part}{after}"), format!("x{part}")))
}

proptest! {
    #[test]
    fn find_in_when_text_is_a_part_of_the_name_should_match_and_highlight_it((name, part) in name_with_part()) {
        // Arrange
        let query = SearchQuery::parse(&part).expect("the part starts with a letter");

        // Act
        let found = query.find_in(&name);

        // Assert
        let ranges = found.unwrap_or_default();
        prop_assert!(!ranges.is_empty(), "{part:?} is in {name:?}");
        prop_assert!(marked(&name, &ranges).is_some(), "{ranges:?} in {name:?}");
    }

    #[test]
    fn find_in_when_text_and_name_are_anything_should_highlight_only_whole_characters_in_order(text in "\\PC{0,24}", name in "\\PC{0,48}") {
        // Arrange
        let query = SearchQuery::parse(&format!("x{text}")).expect("the text starts with a letter");

        // Act
        let found = query.find_in(&name);

        // Assert
        prop_assert!(found.is_none_or(|ranges| marked(&name, &ranges).is_some()), "{text:?} in {name:?}");
    }
}
