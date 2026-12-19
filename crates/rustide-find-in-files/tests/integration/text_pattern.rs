//! Integration tests for what Find in Files takes for a match: the options of FINDFILES-003, regular expressions (FINDFILES-015, FINDFILES-017), and texts of
//! every kind.

use std::fs;

use rustide_testkit::DeterministicRandom;
use rustide_text::{ByteOffset, TextEncoding, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_shell::{FIND_ALL, FindShell, SEARCH, file_name, highlights, items, operation, places, refusal};

/// The file that the tests search, the only one of the solution.
const FILE: &str = "Shop/App/Cart.txt";

/// Searches with a regular expression.
const EXPRESSION: (&str, &str) = ("useRegularExpressions", "true");

/// Tells capitals from small letters.
const MATCH_CASE: (&str, &str) = ("matchCase", "true");

/// Finds only whole words.
const WHOLE_WORD: (&str, &str) = ("matchWholeWord", "true");

/// A result as a test writes it down: its line, its column and its highlighted parts.
type Found<'text> = (u64, u64, Vec<&'text str>);

/// Returns a solution that holds only [`FILE`], and the shell with it open.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn one_file() -> Result<(SolutionOnDisk, FindShell), String> {
    let mut files = SolutionOnDisk::new();
    files.write(FILE, "");
    files.add_project("App", &[FILE]);
    let shell = FindShell::new(&files)?;
    Ok((files, shell))
}

/// Returns the line, the column and the highlighted parts of each result in `results`.
fn found(results: &Value) -> Vec<Found<'_>> {
    let parts = items(results).iter().map(|item| highlights(item).into_iter().flatten().collect());
    places(results).into_iter().zip(parts).map(|((_, line, column), highlighted)| (line, column, highlighted)).collect()
}

/// Covers FINDFILES-003 and FINDFILES-033: Match case and Match whole word, and plain texts whose signs mean something in expressions.
#[test]
fn find_all_when_options_are_chosen_should_find_only_what_they_allow() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    let words = "cart\ncartwheel\n_cart\ncart1\n(cart)\n\u{e9}cart\nrecart\nCART's";
    let signs = r"a.b a+b axb (a|b) [a] $1^ \d";
    let cases = [
        ("any case", "Total TOTAL tOtAl", "total", &[][..], vec![(1, 1, vec!["Total", "TOTAL", "tOtAl"])]),
        ("this case", "Total TOTAL total", "TOTAL", &[MATCH_CASE], vec![(1, 7, vec!["TOTAL"])]),
        ("any case beyond ASCII", "\u{c9}T\u{c9} \u{e9}t\u{e9}", "\u{e9}T\u{e9}", &[], vec![(1, 1, vec!["\u{c9}T\u{c9}", "\u{e9}t\u{e9}"])]),
        ("this case beyond ASCII", "\u{c9}T\u{c9} \u{e9}t\u{e9}", "\u{e9}t\u{e9}", &[MATCH_CASE], vec![(1, 5, vec!["\u{e9}t\u{e9}"])]),
        ("whole words", words, "cart", &[WHOLE_WORD], vec![(1, 1, vec!["cart"]), (5, 2, vec!["cart"]), (8, 1, vec!["CART"])]),
        ("whole words in this case", words, "cart", &[WHOLE_WORD, MATCH_CASE], vec![(1, 1, vec!["cart"]), (5, 2, vec!["cart"])]),
        ("several words as one", "a b, a bc, a b", "a b", &[WHOLE_WORD], vec![(1, 1, vec!["a b", "a b"])]),
        ("a sign of expressions", signs, "a.b", &[], vec![(1, 1, vec!["a.b"])]),
        ("more signs of expressions", signs, r"(a|b) [a] $1^ \d", &[], vec![(1, 13, vec![r"(a|b) [a] $1^ \d"])]),
        ("matches that overlap", "aaaaa", "aa", &[], vec![(1, 1, vec!["aa", "aa"])]),
        ("white space", "a  b", "  ", &[], vec![(1, 2, vec!["  "])]),
        ("nothing", "Total", "Price", &[], vec![]),
    ];

    for (case, contents, text, options, expected) in cases {
        files.write(FILE, contents);

        // Act
        let results = shell.find(text, options);

        // Assert
        assert_eq!(found(&results), expected, "{case}: {results}");
        assert_eq!(results["counts"]["matchingLines"], expected.len(), "{case}: {results}");
    }
}

/// Covers FINDFILES-015: the expressions people use, which mean the same in .NET.
#[test]
fn find_all_when_the_text_is_an_expression_should_find_what_it_describes() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    let cases = [
        ("a repeated class", "Total1 Total22 Totals", r"Total\d+", &[][..], vec![(1, 1, vec!["Total1", "Total22"])]),
        ("a choice", "a cat, a dog", "cat|dog", &[], vec![(1, 3, vec!["cat", "dog"])]),
        ("a named group", "public int Total()", r"(?<kind>int|long)\s+\w+\(\)", &[], vec![(1, 8, vec!["int Total()"])]),
        ("as few as possible", "'a' and 'b'", "'.*?'", &[], vec![(1, 1, vec!["'a'", "'b'"])]),
        ("any case", "CART cart", "c[a-z]rt", &[], vec![(1, 1, vec!["CART", "cart"])]),
        ("this case", "CART cart", "c[a-z]rt", &[MATCH_CASE], vec![(1, 6, vec!["cart"])]),
        ("a class of letters", "\u{c9}t\u{e9} ete", r"\p{Lu}\w+", &[MATCH_CASE], vec![(1, 1, vec!["\u{c9}t\u{e9}"])]),
        ("a word boundary", "cart cartwheel", r"\bcart\b", &[], vec![(1, 1, vec!["cart"])]),
        ("a whole word", "Carts Cart", "cart", &[WHOLE_WORD], vec![(1, 7, vec!["Cart"])]),
        ("a choice of whole words", "CartItem Cart", "Cart|CartItem", &[WHOLE_WORD], vec![(1, 1, vec!["CartItem", "Cart"])]),
        ("a dot ends with the line", "ab\r\nab\nab\rab", "a.*", &[], (1..=4).map(|line| (line, 1, vec!["ab"])).collect()),
        ("the end of a line", "Cart\r\nCart x\nCart\rCart", "Cart$", &[], [1, 3, 4].map(|line| (line, 1, vec!["Cart"])).to_vec()),
        ("the start of a line", " Cart\r\nCart\nCart\rCart", "^Cart", &[], (2..=4).map(|line| (line, 1, vec!["Cart"])).collect()),
    ];

    for (case, contents, text, options, expected) in cases {
        files.write(FILE, contents);

        // Act
        let results = shell.find(text, &[&[EXPRESSION], options].concat());

        // Assert
        assert_eq!(found(&results), expected, "{case}: {results}");
    }
}

/// Covers FINDFILES-041 and FINDFILES-015: a match over several lines is one result, at the line where it begins.
#[test]
fn find_all_when_a_match_spans_lines_should_list_the_line_where_it_begins() {
    for line_break in ["\n", "\r\n", "\r"] {
        // Arrange
        let (files, shell) = one_file().expect("the shell can be set up");
        files.write(FILE, ["first", "  int Total", "  {", "  }", "int Total", "{ int Total", "{"].join(line_break));

        // Act
        let results = shell.find(r"int Total\s*\{", &[EXPRESSION]);

        // Assert
        let lines: Vec<(u64, u64)> = found(&results).into_iter().map(|(line, column, _)| (line, column)).collect();
        assert_eq!(lines, [(2, 3), (5, 1), (6, 3)], "{line_break:?}: {results}");
        assert_eq!(results["results"][0]["text"], "int Total", "{line_break:?}: {results}");
        assert_eq!(highlights(&results["results"][0]), [Some("int Total")], "{line_break:?}: {results}");
        assert_eq!(results["counts"]["matchingLines"], 3, "{line_break:?}: {results}");
    }
}

/// Covers FINDFILES-041 and FINDFILES-015: an expression that matches no characters, such as the one for empty lines, finds the lines where it does.
#[test]
fn find_all_when_matches_are_empty_should_list_their_lines_once() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    let cases = [("empty lines", "a\n\nb\r\n\r\nc", "^$", vec![2, 4]), ("anywhere", "abc\nx", "x*", vec![1, 2]), ("every start", "a\n\nb", "^", vec![1, 2, 3])];

    for (case, contents, text, expected) in cases {
        files.write(FILE, contents);

        // Act
        let results = shell.find(text, &[EXPRESSION]);

        // Assert
        let lines: Vec<u64> = found(&results).into_iter().map(|(line, _, _)| line).collect();
        assert_eq!(lines, expected, "{case}: {results}");
    }
}

/// Covers FINDFILES-033: lines are counted as the editor counts them, whatever ends them.
#[test]
fn find_all_when_lines_end_in_different_ways_should_give_the_lines_of_the_editor() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    let cases = [
        ("LF", "a\nb\n Total", (3, 2)),
        ("CRLF", "a\r\nb\r\n Total", (3, 2)),
        ("CR", "a\rb\r Total", (3, 2)),
        ("mixed", "a\r\n\r\n\rb\n Total\r\n", (5, 2)),
        ("separators the editor does not break at", "a\u{2028}b\u{85}\u{b}\u{c} Total", (1, 8)),
        ("no line break", "Total", (1, 1)),
    ];

    for (case, contents, expected) in cases {
        files.write(FILE, contents);

        // Act
        let results = shell.find("Total", &[]);

        // Assert
        let positions: Vec<(u64, u64)> = found(&results).into_iter().map(|(line, column, _)| (line, column)).collect();
        assert_eq!(positions, [expected], "{case}: {results}");
    }
}

/// Covers FINDFILES-011 and FINDFILES-033: a file is read in its own encoding, whose byte order mark is no part of the text. Columns count UTF-16 units.
#[test]
fn find_all_when_files_have_different_encodings_should_find_the_text_in_each() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");

    for encoding in [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian] {
        files.write(FILE, encoding.encode("Total\n\u{e9}\u{1d11e} Total \u{6f22}\u{5b57}\n"));

        // Act
        let results = shell.find("Total", &[]);

        // Assert
        assert_eq!(found(&results), [(1, 1, vec!["Total"]), (2, 5, vec!["Total"])], "{}: {results}", encoding.name());
        assert_eq!(results["results"][1]["text"], "\u{e9}\u{1d11e} Total \u{6f22}\u{5b57}", "{}: {results}", encoding.name());
    }
}

/// Covers FINDFILES-033: the text of a result has no spaces at its beginning, except those that were searched for; its column is the one in the file.
#[test]
fn find_all_when_a_line_is_indented_should_show_it_without_the_indentation() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    files.write(FILE, "    \tint Total;\r\n");

    // Act
    let word = shell.find("Total", &[]);
    let spaces = shell.find("  ", &[]);

    // Assert
    assert_eq!(found(&word), [(1, 10, vec!["Total"])], "{word}");
    assert_eq!(word["results"][0]["text"], "int Total;", "{word}");
    assert_eq!(word["results"][0]["isCut"], false, "{word}");
    assert_eq!(found(&spaces), [(1, 1, vec!["  ", "  "])], "{spaces}");
}

/// Covers FINDFILES-041 and the edge case of very long lines: the result shows the part around the first match and says that it is only a part.
#[test]
fn find_all_when_a_line_is_very_long_should_show_the_part_around_the_first_match() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    let (before, after) = ("\u{e9}".repeat(50_000), "y".repeat(50_000));
    files.write(FILE, format!("short\n{before}Total{after}Total"));

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    let item = &results["results"][0];
    let text = item["text"].as_str().unwrap_or_default();
    assert_eq!(found(&results), [(2, 50_001, vec!["Total"])], "the second match is outside the part");
    assert!(text.contains("\u{e9}Totaly"), "the part does not show what is around the match: {text}");
    assert!((5_000..=10_000).contains(&text.chars().count()), "the part has {} characters", text.chars().count());
    assert_eq!(item["isCut"], true);
    assert_eq!(results["counts"]["matchingLines"], 1);
}

/// Covers FINDFILES-041: a line is cut only when it is longer than 10,000 characters, however many bytes they take, and so is a match.
#[test]
fn find_all_when_a_line_has_as_many_characters_as_are_shown_should_show_it_whole() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");

    for (length, is_cut) in [(9_999, false), (10_000, false), (10_001, true)] {
        let line = format!("Total{}", "\u{1d11e}".repeat(length - 5));
        files.write(FILE, format!("\t{line}\n"));

        // Act
        let start = shell.find("Total", &[]);
        let whole = shell.find("Total.*", &[EXPRESSION]);

        // Assert
        for results in [&start, &whole] {
            let item = &results["results"][0];
            let text = item["text"].as_str().unwrap_or_default();
            assert_eq!(item["isCut"], is_cut, "{length} characters, {} shown", text.chars().count());
            assert_eq!(text == line, !is_cut, "{length} characters, {} shown", text.chars().count());
            assert!(text.chars().count() <= 10_000, "{length} characters, {} shown", text.chars().count());
        }
        assert!(highlights(&whole["results"][0]) == [whole["results"][0]["text"].as_str()], "{length} characters: the match is not the whole line");
    }
}

/// Covers FINDFILES-017: what is wrong is said, nothing starts, and the results of the last search stay.
#[test]
fn find_all_when_the_expression_is_not_valid_should_say_what_is_wrong_and_keep_the_results() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    files.write(FILE, "Total (");
    let earlier = shell.find("Total", &[]);

    for text in ["(", ")", "[a-", "a{2,1}", "*", r"\", "(?<>a)", "(?<name", r"\p{Nothing}", "a)|(b"] {
        for whole_word in ["false", "true"] {
            // Act
            let outcome = shell.run(FIND_ALL, &[("text", text), EXPRESSION, ("matchWholeWord", whole_word)]);

            // Assert
            let message = refusal(&outcome).unwrap_or_default();
            assert!(message.chars().any(char::is_alphabetic), "{text}: {outcome:?}");
            assert!(!message.contains('\n'), "{text}: the message has to fit on the line under the box: {message}");
            assert_eq!(shell.results(), earlier, "{text}");
        }
    }
    assert_eq!(found(&shell.find("(", &[])), [(1, 7, vec!["("])], "the same text is fine when it is no expression");
}

/// Covers FINDFILES-015: what .NET knows and the engine does not is named as such, not called a mistake.
#[test]
fn find_all_when_the_expression_needs_what_the_engine_lacks_should_say_that_it_is_not_supported() {
    // Arrange
    let (files, shell) = one_file().expect("the shell can be set up");
    files.write(FILE, "Total");
    let cases =
        ["(?=T)", "(?!T)o", "(?<=T)o", "(?<!T)o", r"(o)\1", r"(?<letter>o)\k<letter>", "(?>o+)", "(?(T)o|a)", r"\GTotal", r"Total\Z", "(?<open-close>o)"];

    for text in cases {
        // Act
        let outcome = shell.run(FIND_ALL, &[("text", text), EXPRESSION]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|message| message.contains("not supported")), "{text}: {outcome:?}");
        assert_eq!(shell.results()["search"], Value::Null, "{text}");
    }
}

/// Covers FINDFILES-004: an empty text is searched for nowhere. An option that is neither on nor off is refused too.
#[test]
fn find_all_when_an_argument_makes_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let (_files, shell) = one_file().expect("the shell can be set up");
    let before = shell.state(SEARCH);
    let cases = [
        vec![],
        vec![("text", "")],
        vec![("text", "Total"), ("matchCase", "maybe")],
        vec![("text", "Total"), ("matchWholeWord", "")],
        vec![("text", "Total"), ("useRegularExpressions", "true ")],
    ];

    for arguments in cases {
        // Act
        let outcome = shell.run(FIND_ALL, &arguments);

        // Assert
        assert!(refusal(&outcome).is_some(), "{arguments:?}: {outcome:?}");
        assert_eq!(operation(&outcome), None, "{arguments:?}");
        assert_eq!(shell.results()["search"], json!(null), "{arguments:?}");
        assert_eq!(shell.state(SEARCH), before, "{arguments:?}");
    }
    assert!(before.is_object(), "there is no state {SEARCH}");
}

/// Returns the line and the column of the first occurrence of `needle` in each line of `text` that has one, as the editor counts them.
fn expected_positions(text: &str, needle: &str) -> Vec<(u64, u64)> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let number = |index: usize| u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1);
    let mut positions: Vec<(u64, u64)> = Vec::new();
    for (start, _) in text.match_indices(needle) {
        let position = snapshot.position_of(ByteOffset::new(start));
        let line = number(position.line.get());
        if positions.last().is_none_or(|(last, _)| *last != line) {
            let before = text.get(start.saturating_sub(position.offset_in_line.get())..start).unwrap_or_default();
            positions.push((line, number(before.encode_utf16().count())));
        }
    }
    positions
}

/// Covers FINDFILES-033 for texts nobody thought of: every occurrence is found, where the editor has it.
#[test]
fn find_all_when_texts_are_random_should_find_every_occurrence_where_the_editor_has_it() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let mut files = SolutionOnDisk::new();
    let names: Vec<String> = (0..60).map(|index| format!("Shop/App/Text{index:02}.txt")).collect();
    let separators = ["\n", "\r\n", "\r", "ab", "  "];
    for name in &names {
        let pieces: Vec<String> = (0..40).map(|_| random.text(0..=6) + separators[random.usize_in(0..=separators.len() - 1)]).collect();
        files.write(name, pieces.concat());
    }
    files.add_project("App", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for needle in ["a", "ab", "\u{e9}", "\u{1f980}", "b", " "] {
        // Act
        let results = shell.find(needle, &[MATCH_CASE]);

        // Assert
        for name in &names {
            let text = fs::read_to_string(files.path(name)).expect("the file was written");
            let of_file = items(&results).iter().zip(places(&results)).filter(|(item, _)| name.ends_with(&file_name(item)));
            let actual: Vec<(u64, u64)> = of_file.map(|(_, (_, line, column))| (line, column)).collect();
            assert_eq!(actual, expected_positions(&text, needle), "{needle:?} in {name}: {text:?}");
        }
    }
}
