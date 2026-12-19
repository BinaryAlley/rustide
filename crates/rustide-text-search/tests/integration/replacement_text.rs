//! Integration tests for [`ReplacementText`]: what takes the place of a match (FINDFILES-056, FINDFILES-058 and QUICKFIND-022). What replacing in files makes
//! of it is tested there.

use std::{ops::Range, sync::atomic::AtomicBool};

use regex::Regex;
use rustide_text::{ByteOffset, TextEdit};
use rustide_text_search::{PatternReplacement, ReplacementText, TextPattern, TextQuery};

/// How a replacement is made: what it does not name is off.
#[derive(Debug, Clone, Copy, Default)]
struct Options {
    /// The text to find is a regular expression, and the new text may name its groups.
    is_expression: bool,
    /// The new text takes over the capitals of the old one.
    should_preserve_case: bool,
}

/// Regular expressions, and nothing else.
const EXPRESSION: Options = Options { is_expression: true, should_preserve_case: false };

/// Preserve case, and nothing else.
const PRESERVE_CASE: Options = Options { is_expression: false, should_preserve_case: true };

/// Returns `contents` after every match of `text` has been replaced by `new_text`, in a file whose lines end with `line_break`. Capitals do not count for
/// finding.
///
/// # Errors
///
/// Returns why `text` cannot be searched for.
fn replace(contents: &str, (text, new_text): (&str, &str), options: Options, line_break: &str) -> Result<String, String> {
    let query = TextQuery { text: text.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: options.is_expression };
    let pattern = TextPattern::new(&query)?.compile()?;
    let typed =
        ReplacementText { text: new_text.to_owned(), should_use_expressions: options.is_expression, should_preserve_case: options.should_preserve_case };
    let replacement = typed.for_pattern(&pattern);
    Ok(pattern.replace_all(contents, |found: &regex::Captures<'_>| replacement.for_match(found, line_break)).into_owned())
}

/// Covers FINDFILES-058: without regular expressions every character of the new text stands for itself.
#[test]
fn for_match_when_the_text_is_plain_should_return_what_was_typed() {
    let cases = [
        ("a Total b", "Sum", "a Sum b"),
        ("Total", "Total Total", "Total Total"),
        ("a Total b", "", "a  b"),
        ("Total", r"$1 ${name} $$ $0 \n \t \\", r"$1 ${name} $$ $0 \n \t \\"),
        ("Total", "é😀", "é😀"),
    ];

    for (contents, new_text, expected) in cases {
        // Act
        let text = replace(contents, ("Total", new_text), Options::default(), "\n").expect("the text can be searched for");

        // Assert
        assert_eq!(text, expected, "{new_text:?}");
    }
}

/// Covers FINDFILES-056 and FINDFILES-058: the groups of a regular expression in the new text, after .NET's public description of replacement patterns.
#[test]
fn for_match_when_the_new_text_names_groups_should_put_in_what_they_matched() {
    let pair = r"(\w+)=(\w+)";
    let named_pair = r"(?<name>\w+)=(?<value>\w+)";
    let cases = [
        ("numbers", "a=1", (pair, "$2=$1"), "1=a"),
        ("names", "a=1", (named_pair, "${value}=${name}"), "1=a"),
        ("the number of a named group", "a=1", (named_pair, "$2=$1"), "1=a"),
        ("the whole match", "a=1", (pair, "<$0>"), "<a=1>"),
        ("a number in braces", "a=1", (pair, "${2}0"), "10"),
        ("letters after a number", "a=1", (pair, "$1x_$2y"), "ax_1y"),
        ("a dollar sign", "a=1", (pair, "$$1 $$$1"), "$1 $a"),
        ("a dollar sign that stands for nothing", "a=1", (pair, "$ $- 5$"), "$ $- 5$"),
        ("a number without a group", "a=1", (pair, "$3 ${3}"), "$3 ${3}"),
        ("a number that is too large for any", "a=1", (pair, "$99999999999999999999999"), "$99999999999999999999999"),
        ("a name without a group", "a=1", (named_pair, "${other} ${"), "${other} ${"),
        ("a name without braces", "a=1", (named_pair, "$name"), "$name"),
        ("a group that took no part", "b", ("(a)|(b)", "[$1$2]"), "[b]"),
        ("what a group matched has signs of its own", r"$1\n", ("(.+)", "<$1>"), r"<$1\n>"),
        ("letters beyond ASCII", "é=ü", (pair, "$2😀$1"), "ü😀é"),
        ("an empty new text", "a=1;", (pair, ""), ";"),
    ];

    for (case, contents, texts, expected) in cases {
        // Act
        let text = replace(contents, texts, EXPRESSION, "\n").expect("the expression is valid");

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Covers FINDFILES-015 and FINDFILES-058: numbers count the groups as .NET does, first those without a name and then those with one, each from left to right.
/// Groups that keep nothing have no number.
#[test]
fn for_match_when_only_some_groups_have_names_should_number_those_without_one_first() {
    let cases = [
        ("one of each", "xy", ("(?<a>x)(y)", "$1$2"), "yx"),
        ("in the order of the numbers already", "xy", ("(x)(?<a>y)", "$1$2"), "xy"),
        ("several of each", "uvwxyz", ("(?<a>u)(v)(?<b>w)(x)(?<c>y)(z)", "$1$2$3-$4$5$6"), "vxz-uwy"),
        ("one inside the other", "xyz", ("(?<a>x(y))(z)", "$1,$2,$3"), "y,z,xy"),
        ("names still find their own", "xy", ("(?<a>x)(y)", "${a}${1}${2}"), "xyx"),
        ("the whole match stays 0", "xy", ("(?<a>x)(y)", "$0"), "xy"),
        ("a number behind the last", "xy", ("(?<a>x)(y)", "$3"), "$3"),
        ("a group that keeps nothing", "xyz", ("(?:x)(?<a>y)(z)", "$1$2$3"), "zy$3"),
        ("a named group that took no part", "y", ("(?<a>x)?(y)", "[$1][$2]"), "[y][]"),
    ];

    for (case, contents, texts, expected) in cases {
        // Act
        let text = replace(contents, texts, EXPRESSION, "\n").expect("the expression is valid");

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Covers FINDFILES-058: the escapes of the new text, which count with regular expressions only.
#[test]
fn for_match_when_the_new_text_has_escapes_should_put_in_what_they_stand_for() {
    for (new_text, expected) in [(r"a\tb", "a\tb"), (r"a\nb", "a\nb"), (r"a\\b", r"a\b"), (r"C:\\new\\total", r"C:\new\total"), (r"\\$1", r"\x")] {
        // Act
        let text = replace("x", ("(x)", new_text), EXPRESSION, "\n").expect("the expression is valid");

        // Assert
        assert_eq!(text, expected, "{new_text:?}");
    }
}

/// Covers FINDFILES-058: whichever line break was typed or written as an escape, the file gets its own. What a group matched stays as it was.
#[test]
fn for_match_when_the_new_text_has_line_breaks_should_put_in_those_of_the_file() {
    for line_break in ["\n", "\r\n", "\r"] {
        for (new_text, options) in
            [("a\nb", Options::default()), ("a\r\nb", Options::default()), ("a\rb", Options::default()), ("a\r\nb", EXPRESSION), (r"a\nb", EXPRESSION)]
        {
            // Act
            let text = replace("x", ("x", new_text), options, line_break).expect("the text can be searched for");

            // Assert
            assert_eq!(text, format!("a{line_break}b"), "{new_text:?} with {options:?} for {line_break:?}");
        }
        let kept = replace("x\r\ny", (r"(x\r\ny)", "<$1>"), EXPRESSION, line_break).expect("the expression is valid");
        assert_eq!(kept, "<x\r\ny>", "{line_break:?}");
    }
}

/// Covers FINDFILES-056 and FINDFILES-058: Preserve case gives each new text the capitals of the old one, and everything else stays as typed.
#[test]
fn for_match_when_preserving_case_should_follow_the_capitals_of_the_match() {
    let both = Options { is_expression: true, should_preserve_case: true };
    let cases = [
        ("each match by itself", "Total total TOTAL", ("total", "sum"), PRESERVE_CASE, "Sum sum SUM"),
        ("a new text typed with a capital", "Total total TOTAL", ("total", "Sum"), PRESERVE_CASE, "Sum sum SUM"),
        ("capitals inside the new text", "Total total TOTAL", ("total", "grandTotal"), PRESERVE_CASE, "GrandTotal grandTotal GRANDTOTAL"),
        ("letters beyond ASCII", "Über über ÜBER", ("über", "ärger"), PRESERVE_CASE, "Ärger ärger ÄRGER"),
        ("a match without letters", "1+1", ("1+1", "two"), PRESERVE_CASE, "two"),
        ("an empty new text", "Total.", ("total", ""), PRESERVE_CASE, "."),
        ("with groups", "Total=1 total=2", (r"(total)=(\d)", "sum$2"), both, "Sum1 sum2"),
        ("switched off", "Total total TOTAL", ("total", "sum"), Options::default(), "sum sum sum"),
    ];

    for (case, contents, texts, options, expected) in cases {
        // Act
        let text = replace(contents, texts, options, "\n").expect("the text can be searched for");

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

/// Returns what puts `<$1>` in the place of the matches of `expression`, and the expression.
fn marking(expression: &str) -> Result<(PatternReplacement, Regex), regex::Error> {
    let pattern = Regex::new(expression)?;
    let new_text = ReplacementText { text: "<$1>".to_owned(), should_use_expressions: true, should_preserve_case: false };
    Ok((new_text.for_pattern(&pattern), pattern))
}

/// Returns the edit that puts `text` in the place of `range`.
fn edit(range: Range<usize>, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), text)
}

/// Covers QUICKFIND-021: every match has its own edit, in the order of the text, and nobody gets any after the work was stopped.
#[test]
fn edits_when_there_are_matches_should_return_one_for_each_unless_stopped() {
    // Arrange
    let (replacement, pattern) = marking("(a|b)x").expect("the expression is right");
    let cases = [
        ("ax \u{e9} bx ax", false, Some(Ok(vec![edit(0..2, "<a>"), edit(6..8, "<b>"), edit(9..11, "<a>")]))),
        ("none", false, Some(Ok(Vec::new()))),
        ("ax", true, None),
    ];

    for (text, is_stopped, expected) in cases {
        // Act
        let edits = replacement.edits(text, &pattern, &AtomicBool::new(is_stopped));

        // Assert
        assert_eq!(edits, expected, "{text}");
    }
}

/// Covers QUICKFIND-024: only a place that is a match when they are counted from the start of the text is replaced, and any other place is safe to ask for.
#[test]
fn edit_at_when_the_place_is_exactly_a_match_should_return_its_edit_only() {
    // Arrange
    let cases = [
        ("the first match", "(aa)", "aaaa", 0..2, true),
        ("the second one", "(aa)", "aaaa", 2..4, true),
        ("letters that two matches share", "(aa)", "aaaa", 1..3, false),
        ("a part of a match", "(aa)", "aaaa", 0..1, false),
        ("an empty match", "(a*)", "b", 0..0, false),
        ("a place behind the end", "(aa)", "aaaa", 40..42, false),
        ("the inside of a character", "(a)", "\u{e9}a", 1..3, false),
        ("the same letters where they are no word", "\\b(aa)", "xaa", 1..3, false),
    ];

    for (case, expression, text, place, is_match) in cases {
        let (replacement, pattern) = marking(expression).expect("the expression is right");

        // Act
        let found = replacement.edit_at(text, &pattern, &place);

        // Assert
        assert_eq!(found, is_match.then(|| edit(place, "<aa>")), "{case}");
    }
}
