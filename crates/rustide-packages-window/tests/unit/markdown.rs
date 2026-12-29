//! Unit tests for reading a README.

use super::*;

/// Returns `text` without any emphasis.
fn plain(text: &str) -> InlineText {
    InlineText { text: text.to_owned(), spans: Vec::new() }
}

/// Covers NUGET-081.
#[test]
fn read_markdown_when_every_part_is_used_should_return_the_blocks() {
    // Arrange
    let text = "# Title\n\nText one\ntwo\n\n- a\n  - b\n1. c\n> q\n```rust\nlet x;\n```\n| A | B |\n|---|---|\n| 1 | 2 |\n---\nSecond\n---";

    // Act
    let blocks = read_markdown(text, false);

    // Assert
    let item = |depth, marker: &str, words| TextBlock::Item { depth, marker: marker.to_owned(), text: plain(words) };
    let row = |is_heading, cells: [&str; 2]| TextBlock::TableRow { is_heading, cells: cells.map(plain).to_vec() };
    let expected = vec![
        TextBlock::Heading(1, plain("Title")),
        TextBlock::Paragraph(plain("Text one two")),
        item(0, "\u{2022}", "a"),
        item(1, "\u{2022}", "b"),
        item(0, "1.", "c"),
        TextBlock::Quotation(plain("q")),
        TextBlock::Code("let x;".to_owned()),
        row(true, ["A", "B"]),
        row(false, ["1", "2"]),
        TextBlock::Rule,
        TextBlock::Heading(2, plain("Second")),
    ];
    assert_eq!(blocks, expected);
}

/// Covers NUGET-081: comments are left out, also over several lines, and lines of nothing but tags are no paragraphs.
#[test]
fn read_markdown_when_html_is_used_should_keep_only_its_text() {
    // Act
    let blocks = read_markdown("a <!-- x\ny --> b\n\n<p align=\"center\">\n\n</p>", false);

    // Assert
    assert_eq!(blocks, [TextBlock::Paragraph(plain("a b"))]);
}

/// Covers NUGET-080: no block is so long that laying it out takes long, and nothing gets lost.
#[test]
fn read_markdown_when_a_line_is_very_long_should_make_several_blocks() {
    for line in ["x".repeat(50_000), "\u{65e5}".repeat(20_000)] {
        // Act
        let blocks = read_markdown(&line, false);

        // Assert
        let texts: Vec<&str> = blocks.iter().filter_map(|block| if let TextBlock::Paragraph(text) = block { Some(text.text.as_str()) } else { None }).collect();
        assert!(texts.iter().all(|text| text.len() <= LONGEST_BLOCK));
        assert_eq!(texts.concat(), line);
    }
}

/// Covers NUGET-080: a text with more lines than anybody reads is cut off, and says so.
#[test]
fn read_markdown_when_there_are_too_many_lines_should_say_that_the_rest_is_missing() {
    // Act
    let blocks = read_markdown(&"# a\n".repeat(MOST_BLOCKS * 3), false);

    // Assert
    assert!(blocks.len() <= MOST_BLOCKS + 1);
    assert_eq!(blocks.last(), Some(&TextBlock::Paragraph(plain(CUT_NOTE))));
}

/// Covers NUGET-080 and NUGET-081: code that does not end, and code with signs that mislead.
#[test]
fn read_markdown_when_code_does_not_end_should_show_the_rest_as_code() {
    // Act
    let blocks = read_markdown("```\n**a**\u{202e}\n\n\tb", false);

    // Assert
    let code = |line: &str| TextBlock::Code(line.to_owned());
    assert_eq!(blocks, [code("**a**\u{fffd}"), code(""), code("    b")]);
}

/// Covers NUGET-081: a license is shown as it is.
#[test]
fn read_plain_text_when_the_text_looks_like_markdown_should_leave_it() {
    // Act
    let blocks = read_plain_text("# MIT\n\n**as is**", true);

    // Assert
    let line = |text: &str| TextBlock::Plain(text.to_owned());
    assert_eq!(blocks, [line("# MIT"), line(""), line("**as is**"), TextBlock::Paragraph(plain(CUT_NOTE))]);
}
