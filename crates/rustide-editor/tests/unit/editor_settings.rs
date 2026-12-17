//! Unit tests for [`EditorSettings`] and [`Indentation`].

use crate::{EditorSettings, Indentation};

#[test]
fn detect_when_lines_are_indented_should_follow_the_most_common_indentation() {
    // Arrange
    let cases = [
        ("a\n\tb\n\tc\n    d", Some(Indentation::Tabs)),
        ("a\n  b\n\tc\n    d", Some(Indentation::Spaces)),
        ("\tb\n  c", Some(Indentation::Spaces)),
        ("a\nb\n", None),
        ("", None),
    ];

    for (text, expected) in cases {
        // Act
        let detected = Indentation::detect(text);

        // Assert
        assert_eq!(detected, expected, "text: {text:?}");
    }
}

#[test]
fn short_name_and_default_when_called_should_describe_the_settings() {
    // Act
    let settings = EditorSettings::default();

    // Assert
    assert_eq!((Indentation::Spaces.short_name(), Indentation::Tabs.short_name()), ("SPC", "TAB"));
    assert_eq!((settings.tab_size, settings.indent_size, settings.indentation), (4, 4, Indentation::Spaces));
}
