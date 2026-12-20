//! Unit tests for [`DescriptionLine`].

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
