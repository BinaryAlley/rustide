//! Unit tests for [`ConventionFile`].

use crate::{CodingConventions, ConventionFile, IndentStyle};

/// Returns the conventions of the file at `path` by a convention file that holds `text`.
fn conventions_of(text: &str, path: &str) -> CodingConventions {
    let mut conventions = CodingConventions::default();
    ConventionFile::parse(text.as_bytes()).apply_to(path, &mut conventions);
    conventions
}

/// Covers CONVENTION-011 and CONVENTION-012.
#[test]
fn apply_to_when_sections_match_should_let_the_later_one_win() {
    // Arrange
    let text = "; a comment\n# another\n  [*]  \n INDENT_SIZE = 2 \nindent_style=space\n\n[*.cs]\r\nindent_size = 3\r\n[*.vb]\nindent_size = 5\n";

    // Act
    let conventions = conventions_of(text, "x/a.cs");

    // Assert
    assert_eq!((conventions.indent_size(), conventions.indent_style()), (Some(3), Some(IndentStyle::Space)));
}

/// Covers CONVENTION-012: what is no section and no pair counts for nothing, also not for the section before it.
#[test]
fn apply_to_when_lines_are_broken_should_skip_them() {
    let cases = [
        ("indent_size = 2\n[*]\n", None),
        ("[*]\nindent_size\nindent_size: 3\n= 4\n", None),
        ("[*]\nindent_size = 2 ; no comment\n", None),
        ("[*]\nindent_size = 2\n[*.md] # no header\nindent_size = 3\n", Some(2)),
        ("[*]\nindent_size = 2\n[*\nindent_size = 3\n", Some(2)),
        ("[*]\nindent_size = 2 = 3\n", None),
        ("[*]\nindent_size = 2", Some(2)),
        ("", None),
    ];
    for (text, expected) in cases {
        // Act
        let found = conventions_of(text, "a.cs").indent_size();

        // Assert
        assert_eq!(found, expected, "{text:?}");
    }
}

/// Covers CONVENTION-010 and CONVENTION-012: only what stands above the first section makes a file the last one, and the last such pair counts.
#[test]
fn is_root_when_the_pair_stands_in_different_places_should_look_above_the_sections() {
    let cases = [
        ("root = true\n", true),
        ("Root=TRUE\n[*]\n", true),
        ("[*]\nroot = true\n", false),
        ("root = true\nroot = false\n", false),
        ("root = yes\n", false),
        ("", false),
    ];
    for (text, expected) in cases {
        // Act
        let file = ConventionFile::parse(text.as_bytes());

        // Assert
        assert_eq!(file.is_root(), expected, "{text:?}");
    }
}

/// Covers CONVENTION-070.
#[test]
fn parse_when_the_bytes_are_not_all_text_should_use_the_rest() {
    // Arrange
    let bytes = b"\xEF\xBB\xBFroot = true\n[*\xFF.cs]\nindent_size = 3\n[*]\ntab_width = 8\nindent_style = \xFF\n";
    let mut conventions = CodingConventions::default();

    // Act
    let file = ConventionFile::parse(bytes);
    file.apply_to("a.cs", &mut conventions);

    // Assert
    assert!(file.is_root());
    assert_eq!((conventions.indent_size(), conventions.tab_size(), conventions.indent_style()), (None, Some(8), None));
}

/// Covers CONVENTION-070: a value that is too long is as if its line were not there, and a pattern that is too long matches nothing.
#[test]
fn apply_to_when_names_and_values_are_too_long_should_leave_them_out() {
    // Arrange
    let text = format!("[*]\nindent_size = 2\nindent_size = {}\n[{{*,{}}}]\nindent_size = 5\n", "9".repeat(4_097), "x".repeat(1_024));

    // Act
    let found = conventions_of(&text, "a.cs").indent_size();

    // Assert
    assert_eq!(found, Some(2));
}
