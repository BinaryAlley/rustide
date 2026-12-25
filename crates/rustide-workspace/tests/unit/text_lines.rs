//! Unit tests for [`TextLines`] and what the lines of an XML file are read and written with.

use crate::text_lines::{TextLines, attribute_of, escape_xml, indent_of};

/// Covers BUILDCONFIG-050: a text that is split and joined is what it was, with either line ending, and with or without one at its end.
#[test]
fn join_when_no_line_changed_should_return_the_text() {
    for text in ["", "\n", "one", "one\n", "one\ntwo", "one\r\ntwo\r\n", "\r\none\r\n"] {
        // Act
        let split = TextLines::of(text);

        // Assert
        assert_eq!(split.join(&split.to_owned_lines()), text, "{text:?}");
        assert!(split.lines().iter().all(|line| !line.contains(['\r', '\n'])), "{text:?}");
    }
}

/// Covers BUILDCONFIG-050: the indentation of a line is all white space before its first other character.
#[test]
fn indent_of_when_a_line_is_indented_should_return_the_white_space() {
    // Assert
    assert_eq!(indent_of("\t  <Project />"), "\t  ");
    assert_eq!(indent_of("<Project />"), "");
}

/// Covers BUILDCONFIG-050: an attribute is found by its name, and one that is missing or has no end is none.
#[test]
fn attribute_of_when_the_line_holds_it_or_not_should_return_its_value_or_none() {
    // Assert
    assert_eq!(attribute_of("<Project Path=\"App/App.csproj\" />", "Path").as_deref(), Some("App/App.csproj"));
    assert_eq!(attribute_of("<Project Path=\"App/App.csproj\" />", "Name"), None);
    assert_eq!(attribute_of("<Project Path=\"App/App.csproj", "Path"), None);
}

/// Covers BUILDCONFIG-050: what XML gives a meaning is escaped.
#[test]
fn escape_xml_when_the_text_has_markup_should_escape_it() {
    // Assert
    assert_eq!(escape_xml("A & B <C>"), "A &amp; B &lt;C&gt;");
}
