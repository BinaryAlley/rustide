//! Unit tests for [`DescriptionLine`].

use gpui::{FontWeight, HighlightStyle};
use rustide_language::DescriptionPart;
use rustide_syntax::Classification;
use rustide_theme::Theme;

use crate::description_text::DescriptionLine;

/// Returns a part with `text`, colored as a keyword or not.
fn part(text: &str, is_keyword: bool) -> DescriptionPart {
    DescriptionPart { text: text.to_owned(), classification: is_keyword.then(|| Classification::new("keyword")) }
}

/// Covers SYMINFO-010, SYMINFO-011 and COMPLETION-144: each line is one text, with the places of its code in it.
#[test]
fn all_of_when_parts_have_line_breaks_should_make_one_text_for_each_line() {
    // Arrange
    let parts = [part("a ", false), part("void", true), part(" b\n\nnext ", false), part("in\nt", true)];

    // Act
    let lines = DescriptionLine::all_of(&parts, &Theme::dark());

    // Assert
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_ref()).collect();
    assert_eq!(texts, ["a void b", "", "next in", "t"]);
    let colored: Vec<Vec<&str>> = lines.iter().map(|line| line.colors.iter().filter_map(|(range, _)| line.text.get(range.clone())).collect()).collect();
    assert_eq!(colored, [vec!["void"], Vec::new(), vec!["in"], vec!["t"]]);
}

#[test]
fn all_of_when_there_are_no_parts_should_return_one_empty_line() {
    // Act
    let lines = DescriptionLine::all_of(&[], &Theme::dark());

    // Assert
    assert_eq!(lines.iter().map(|line| line.text.as_ref()).collect::<Vec<_>>(), [""]);
}

/// Covers PARAMINFO-006 and PARAMINFO-007: a weight stays beside the color, also on parts without a color.
#[test]
fn styled_when_parts_have_a_weight_should_keep_it_with_the_color() {
    // Arrange
    let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
    let (plain, keyword) = (part("name", false), part("string", true));

    // Act
    let lines = DescriptionLine::styled([(&keyword, bold), (&plain, bold), (&plain, HighlightStyle::default())], &Theme::dark());

    // Assert
    let styles: Vec<_> = lines.iter().flat_map(|line| &line.colors).map(|(range, style)| (range.clone(), style.font_weight, style.color.is_some())).collect();
    assert_eq!(styles, [(0..6, Some(FontWeight::BOLD), true), (6..10, Some(FontWeight::BOLD), false)]);
}

/// Covers PARAMINFO-006: a signature is one text, which only the width of the editor wraps.
#[test]
fn joined_when_parts_have_line_breaks_should_make_one_line_with_its_colors_in_place() {
    // Arrange
    let parts = [part("a\n", false), part("void", true)];

    // Act
    let line = DescriptionLine::joined(parts.iter().map(|part| (part, HighlightStyle::default())), &Theme::dark());

    // Assert
    assert_eq!(line.text.as_ref(), "a void");
    assert_eq!(line.colors.iter().map(|(range, _)| (range.start, range.end)).collect::<Vec<_>>(), [(2, 6)]);
}

/// Covers the cut of long documentation in the edge cases of specs/editor/parameter-info.md.
#[test]
fn cut_when_called_should_end_the_text_and_its_colors_with_an_ellipsis() {
    // Arrange
    let cases =
        [("in the text", "one two three", 7, "one t\u{2026}"), ("a short text", "a", 1, "\u{2026}"), ("behind the end", "one two", 100, "one t\u{2026}")];

    for (case, text, end, expected) in cases {
        let mut line = DescriptionLine::joined([(&part(text, true), HighlightStyle::default())], &Theme::dark());

        // Act
        line.cut(end);

        // Assert
        assert_eq!(line.text.as_ref(), expected, "case: {case}");
        assert!(line.colors.iter().all(|(range, _)| range.end < line.text.len()), "case: {case}");
    }
}
