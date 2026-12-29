//! Unit tests for [`CodingConventions`].

use crate::{CodingConventions, FinalLineBreak, IndentStyle, LineEnding, TextEncoding, TextTidying};

/// The pairs of a case, each with its name and its value.
type Pairs = &'static [(&'static str, &'static str)];

/// Returns the conventions that `pairs` give, one after another.
fn conventions_of(pairs: &[(&str, &str)]) -> CodingConventions {
    let mut conventions = CodingConventions::default();
    for (name, value) in pairs {
        conventions.set(name, value);
    }
    conventions
}

/// Covers CONVENTION-012, CONVENTION-030, CONVENTION-032 and CONVENTION-050.
#[test]
fn set_when_the_value_is_known_should_take_it_without_regard_to_case() {
    // Act
    let conventions = conventions_of(&[("indent_style", "TAB"), ("end_of_line", "CrLf"), ("charset", "UTF-8-bom")]);

    // Assert
    assert_eq!(conventions.indent_style(), Some(IndentStyle::Tab));
    assert_eq!(conventions.line_ending(), Some(LineEnding::CarriageReturnLineFeed));
    assert_eq!(conventions.encoding(), Some(TextEncoding::Utf8WithByteOrderMark));
}

/// Covers CONVENTION-013 and CONVENTION-081: every other value takes back what was said before, and other names change nothing.
#[test]
fn set_when_the_value_is_unset_or_unknown_should_take_the_convention_back() {
    let known = [
        ("indent_style", "space"),
        ("indent_size", "2"),
        ("tab_width", "3"),
        ("end_of_line", "lf"),
        ("charset", "latin1"),
        ("trim_trailing_whitespace", "true"),
        ("insert_final_newline", "false"),
    ];
    for value in ["unset", "UNSET", "wide", "", "0", "65", "-1", "2.5"] {
        // Arrange
        let mut pairs = known.to_vec();
        pairs.extend(known.map(|(name, _)| (name, value)));
        pairs.push(("max_line_length", value));

        // Act
        let conventions = conventions_of(&pairs);

        // Assert
        assert_eq!(conventions, CodingConventions::default(), "{value:?}");
    }
}

/// Covers CONVENTION-031.
#[test]
fn indent_size_and_tab_size_when_one_follows_from_the_other_should_say_what_counts() {
    let cases: [(Pairs, Option<usize>, Option<usize>); 9] = [
        (&[], None, None),
        (&[("indent_size", "2")], Some(2), Some(2)),
        (&[("indent_size", "2"), ("tab_width", "8")], Some(2), Some(8)),
        (&[("tab_width", "8")], None, Some(8)),
        (&[("indent_size", "tab")], None, None),
        (&[("indent_size", "Tab"), ("tab_width", "8")], Some(8), Some(8)),
        (&[("indent_style", "tab"), ("tab_width", "8")], Some(8), Some(8)),
        (&[("indent_style", "space"), ("tab_width", "8")], None, Some(8)),
        (&[("indent_size", "64"), ("tab_width", "1")], Some(64), Some(1)),
    ];
    for (pairs, indent_size, tab_size) in cases {
        // Act
        let conventions = conventions_of(pairs);

        // Assert
        assert_eq!((conventions.indent_size(), conventions.tab_size()), (indent_size, tab_size), "{pairs:?}");
    }
}

/// Covers CONVENTION-050.
#[test]
fn encoding_when_the_charset_is_known_should_be_that_one() {
    let cases = [
        ("utf-8", TextEncoding::Utf8),
        ("utf-16le", TextEncoding::Utf16LittleEndian),
        ("utf-16be", TextEncoding::Utf16BigEndian),
        ("latin1", TextEncoding::of_code_page(1252)),
    ];
    for (charset, expected) in cases {
        // Act
        let encoding = conventions_of(&[("charset", charset)]).encoding();

        // Assert
        assert_eq!(encoding, Some(expected), "{charset}");
    }
}

/// Covers CONVENTION-040 and CONVENTION-041.
#[test]
fn tidying_when_the_conventions_are_about_saving_should_say_what_to_do() {
    let present = FinalLineBreak::Present(LineEnding::LineFeed);
    let cases: [(Pairs, Option<TextTidying>); 6] = [
        (&[("indent_size", "2")], None),
        (&[("trim_trailing_whitespace", "false")], None),
        (&[("trim_trailing_whitespace", "true")], Some(TextTidying { trims_trailing_white_space: true, final_line_break: None })),
        (&[("insert_final_newline", "true")], Some(TextTidying { trims_trailing_white_space: false, final_line_break: Some(present) })),
        (&[("insert_final_newline", "false")], Some(TextTidying { trims_trailing_white_space: false, final_line_break: Some(FinalLineBreak::Absent) })),
        (
            &[("insert_final_newline", "true"), ("trim_trailing_whitespace", "true")],
            Some(TextTidying { trims_trailing_white_space: true, final_line_break: Some(present) }),
        ),
    ];
    for (pairs, expected) in cases {
        // Act
        let tidying = conventions_of(pairs).tidying(LineEnding::LineFeed);

        // Assert
        assert_eq!(tidying, expected, "{pairs:?}");
    }
}

/// Covers CONVENTION-080 and CONVENTION-081.
#[test]
fn pairs_when_some_conventions_are_known_should_have_only_those() {
    // Arrange
    let all = [
        ("indent_style", "tab"),
        ("indent_size", "TAB"),
        ("tab_width", "8"),
        ("end_of_line", "cr"),
        ("charset", "latin1"),
        ("trim_trailing_whitespace", "TRUE"),
        ("insert_final_newline", "false"),
        ("secret", "value"),
    ];

    // Act
    let (few, many) = (conventions_of(&[("indent_size", "2")]).pairs(), conventions_of(&all).pairs());

    // Assert
    assert_eq!(few, [("indent_size", "2".to_owned())]);
    let expected = all.iter().take(7).map(|(name, value)| (*name, value.to_lowercase()));
    assert_eq!(many, expected.collect::<Vec<_>>());
}
