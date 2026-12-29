//! Unit tests for reading what stands within a paragraph of Markdown.

use super::*;

/// Returns the text of `source`, and its links.
fn read(source: &str) -> (String, Vec<(String, String)>) {
    let references = HashMap::from([("home".to_owned(), "https://home.example/".to_owned())]);
    let read = InlineText::read(source, &references);
    let link = |(range, style): &(Range<usize>, SpanStyle)| Some((read.text.get(range.clone())?.to_owned(), style.link.clone()?));
    let links = read.spans.iter().filter_map(link).collect();
    (read.text.clone(), links)
}

/// Covers NUGET-081.
#[test]
fn read_when_text_is_emphasized_should_name_the_parts() {
    // Act
    let read = InlineText::read("a **b** _c_ `d*e*`", &HashMap::new());

    // Assert
    let bold = SpanStyle { is_bold: true, ..SpanStyle::default() };
    let italic = SpanStyle { is_italic: true, ..SpanStyle::default() };
    let code = SpanStyle { is_code: true, ..SpanStyle::default() };
    assert_eq!(read, InlineText { text: "a b c d*e*".to_owned(), spans: vec![(2..3, bold), (4..5, italic), (6..10, code)] });
}

/// Covers NUGET-027, NUGET-080 and NUGET-081: only whole addresses of the web are links, and no picture is one.
#[test]
fn read_when_links_are_written_should_keep_those_to_the_web() {
    let page = "https://a.example/p";
    let cases = [
        ("a link", format!("[x]({page})"), "x", Some(("x", page))),
        ("a title", format!("[x]({page} \"t\")"), "x", Some(("x", page))),
        ("a reference", "[Home]".to_owned(), "Home", Some(("Home", "https://home.example/"))),
        ("another name", "[here][home]".to_owned(), "here", Some(("here", "https://home.example/"))),
        ("angle brackets", format!("<{page}>"), page, Some((page, page))),
        ("a bare address", format!("see {page}."), "see https://a.example/p.", Some((page, page))),
        ("a picture", "![logo](https://a.example/x.png)".to_owned(), "logo", None),
        ("a picture that is a link", format!("[![logo](https://a.example/x.png)]({page})"), "logo", Some(("logo", page))),
        ("a script", "[x](javascript:alert(1))".to_owned(), "x", None),
        ("a file", "[x](file:///c:/windows)".to_owned(), "x", None),
        ("a place in the repository", "[x](docs/a.md)".to_owned(), "x", None),
    ];
    for (name, source, expected_text, expected_link) in cases {
        // Act
        let (text, links) = read(&source);

        // Assert
        let expected: Vec<_> = expected_link.into_iter().map(|(shown, address)| (shown.to_owned(), address.to_owned())).collect();
        assert_eq!((text.as_str(), links), (expected_text, expected), "{name}");
    }
}

/// Covers NUGET-080 and NUGET-081: what is broken is text, HTML does nothing, and nothing misleads.
#[test]
fn read_when_the_text_is_broken_or_hostile_should_show_it_as_text() {
    let cases = [
        ("no end of bold", "**a", "**a"),
        ("no end of code", "`a", "`a"),
        ("no end of a link", "[a](b", "[a](b"),
        ("no end of a tag", "<b", "<b"),
        ("within a word", "snake_case_name", "snake_case_name"),
        ("a multiplication", "2 * 3 * 4", "2 * 3 * 4"),
        ("escaped signs", "\\*a\\*", "*a*"),
        ("names of characters", "&lt;b&gt; &amp;", "<b> &"),
        ("tags", "<b onclick=\"x()\">a</b><img src=\"https://a.example/x.png\">", "a"),
        ("a script", "<script>go()</script>", "go()"),
        ("a turned direction", "a\u{202e}b", "a\u{fffd}b"),
        ("empty", "", ""),
    ];
    for (name, source, expected) in cases {
        // Act
        let (text, links) = read(source);

        // Assert
        assert_eq!((text.as_str(), links), (expected, Vec::new()), "{name}");
    }
}

/// Covers NUGET-080: signs in each other without end do not exhaust the stack.
#[test]
fn read_when_signs_are_nested_without_end_should_come_to_an_end() {
    for sign in ["[", "]", "*", "**a ", "_", "`", "<", "![", "[a](", "](", "&", "\\", "https://"] {
        // Arrange
        let source = sign.repeat(4_000);

        // Act
        let (text, _) = read(&source);

        // Assert
        assert!(text.len() <= source.len(), "{sign}");
    }
}
