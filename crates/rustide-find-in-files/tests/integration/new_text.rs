//! Integration tests for what becomes of a match (FINDFILES-056 and FINDFILES-058): the new text as it was typed, with the parts of a regular expression, and
//! with the capitals of the old text. Every sign of the new text is tested with `ReplacementText` in `rustide-text-search`.

use rustide_testkit::DeterministicRandom;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    find_shell::{FindShell, value_at},
    replace_shell::on_disk,
};

/// Replaces with a regular expression.
const EXPRESSION: (&str, &str) = ("useRegularExpressions", "true");

/// Returns the shell with a solution whose only file is `Cart.txt`, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn one_file() -> Result<(SolutionOnDisk, FindShell), String> {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.txt", "");
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files)?;
    Ok((files, shell))
}

/// Puts `contents` into the file, replaces `text` by `new_text` in it, and returns what it holds then and how many matches were replaced.
fn replaced((files, shell): &(SolutionOnDisk, FindShell), contents: &str, (text, new_text): (&str, &str), options: &[(&str, &str)]) -> (String, Option<u64>) {
    let path = files.write("Shop/App/Cart.txt", contents);
    let results = shell.replace(text, new_text, options);
    (on_disk(&path), value_at(&results, "/counts/replacements").as_u64())
}

/// Covers FINDFILES-058: without regular expressions every character stands for itself, on both sides. What was put in is not searched again, so a new text
/// that holds the old one comes to an end.
#[test]
fn replace_all_when_the_text_is_plain_should_put_in_exactly_what_was_typed() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");
    let cases = [
        ("one match", "a Total b", ("Total", "Sum"), "a Sum b", 1),
        ("capitals do not count", "total TOTAL", ("Total", "Sum"), "Sum Sum", 2),
        ("matches that touch each other", "TotalTotalTotal", ("Total", "Sum"), "SumSumSum", 3),
        ("matches that would overlap", "aaaaa", ("aa", "b"), "bba", 2),
        ("a new text with the old one in it", "Total", ("Total", "Total Total Total"), "Total Total Total", 1),
        ("a new text that makes the old one with its neighbors", "xaab", ("ab", "b"), "xab", 1),
        ("an empty new text", "a Total b", ("Total", ""), "a  b", 1),
        ("the whole file goes", "Total", ("Total", ""), "", 1),
        ("signs of a regular expression", "a.b (c) axb", ("a.b (c)", r"$1 ${name} $$ $0 \n \t \\"), r"$1 ${name} $$ $0 \n \t \\ axb", 1),
        ("letters beyond ASCII", "é😀é", ("😀", "ü"), "éüé", 1),
    ];

    for (case, contents, texts, expected, count) in cases {
        // Act
        let outcome = replaced(&shell, contents, texts, &[]);

        // Assert
        assert_eq!(outcome, (expected.to_owned(), Some(count)), "{case}");
    }
}

/// Covers FINDFILES-003 and FINDFILES-056: the other options change which matches there are, and not the numbers of the groups.
#[test]
fn replace_all_when_options_are_on_should_replace_only_what_they_allow() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");
    let (word, case_of_letters) = (("matchWholeWord", "true"), ("matchCase", "true"));
    let cases = [
        ("whole words", "total totals", ("(to)(tal)", "$2$1"), [EXPRESSION, word], "talto totals"),
        ("the same case", "total Total", ("(T)(otal)", "$2$1"), [EXPRESSION, case_of_letters], "total otalT"),
        ("both without expressions", "total Total Totals", ("Total", "Sum"), [word, case_of_letters], "total Sum Totals"),
    ];

    for (case, contents, texts, options, expected) in cases {
        // Act
        let (text, _) = replaced(&shell, contents, texts, &options);

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Covers FINDFILES-015 and the edge case of empty matches: each gets the new text once, a line break is not torn apart, and the replacement comes to an end.
#[test]
fn replace_all_when_matches_are_empty_should_put_the_new_text_in_once_at_each() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");
    let cases = [
        ("the start of every line", "one\r\ntwo\nthree", ("^", "// "), "// one\r\n// two\n// three"),
        ("the end of every line", "one\r\ntwo\nthree", ("$", ";"), "one;\r\ntwo;\nthree;"),
        ("where words begin and end", "one two", (r"\b", "|"), "|one| |two|"),
        ("an empty file", "", ("^", "x"), "x"),
        ("a new text that would match again", "a\nb", ("^", r"\n^"), "\n^a\n\n^b"),
    ];

    for (case, contents, texts, expected) in cases {
        // Act
        let (text, _) = replaced(&shell, contents, texts, &[EXPRESSION]);

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Covers FINDFILES-015 and FINDFILES-058: matches over several lines, and line breaks in the new text, which become those of the file whichever were typed.
#[test]
fn replace_all_when_there_are_line_breaks_should_put_in_those_of_the_file() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");
    let expression = &[EXPRESSION][..];
    let cases = [
        ("a match over lines", "a\r\nb\r\nc\r\n", (r"a\r?\nb", "x"), expression, "x\r\nc\r\n"),
        ("a line goes with its end", "a\nTotal\nb\n", (r"Total\n", ""), expression, "a\nb\n"),
        ("an escaped break in a file with CR LF", "a b\r\nc\r\n", (" ", r"\n"), expression, "a\r\nb\r\nc\r\n"),
        ("an escaped break in a file with LF", "a b\nc\n", (" ", r"\n"), expression, "a\nb\nc\n"),
        ("a typed break in a file with CR LF", "a b\r\nc\r\n", (" ", "\n"), &[], "a\r\nb\r\nc\r\n"),
        ("a typed break of the other kind", "a b\nc\n", (" ", "\r\n"), &[], "a\nb\nc\n"),
        ("a typed break with expressions", "a b\r\nc\r\n", (" ", "\n"), expression, "a\r\nb\r\nc\r\n"),
        ("a tab, and a backslash before a letter", "a b", (" ", r"\t\\n"), expression, "a\t\\nb"),
        ("a path", "here", ("here", r"C:\\new\\total"), expression, r"C:\new\total"),
    ];

    for (case, contents, texts, options, expected) in cases {
        // Act
        let (text, _) = replaced(&shell, contents, texts, options);

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Covers FINDFILES-003 and FINDFILES-056: Preserve case is an option of the command, and off when it is left out.
#[test]
fn replace_all_when_preserving_case_should_give_the_new_text_the_capitals_of_the_old_one() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");

    for (options, expected) in [(&[("preserveCase", "true")][..], "Sum sum SUM"), (&[("preserveCase", "false")], "sum sum sum"), (&[], "sum sum sum")] {
        // Act
        let (text, _) = replaced(&shell, "Total total TOTAL", ("total", "sum"), options);

        // Assert
        assert_eq!(text, expected, "{options:?}");
    }
}

/// Covers FINDFILES-058: for a plain text with the same capitals the file holds what replacing in the whole text at once gives, whatever is in it.
#[test]
fn replace_all_when_texts_are_random_should_replace_every_occurrence() {
    // Arrange
    let shell = one_file().expect("the shell can be set up");
    let mut random = DeterministicRandom::default();
    let pieces = ["ab", "a", "b", " ", "\n", "\r\n", "é", "😀", "$1", "\\"];
    let mut text_of = |length: usize| -> String { (0..length).map(|_| pieces[random.usize_in(0..=pieces.len() - 1)]).collect() };

    for text in ["ab", "a", "é", "$1", "\\", " "].repeat(10) {
        let contents = text_of(40);
        // Line breaks would become those of the file.
        let new_text = text_of(3).replace(['\r', '\n'], "");

        // Act
        let (outcome, count) = replaced(&shell, &contents, (text, &new_text), &[("matchCase", "true")]);

        // Assert
        assert_eq!(outcome, contents.replace(text, &new_text), "{text:?} by {new_text:?} in {contents:?}");
        assert_eq!(count, u64::try_from(contents.matches(text).count()).ok(), "{text:?} in {contents:?}");
    }
    assert_eq!(shell.1.active_document(), Value::Null);
}
