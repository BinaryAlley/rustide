//! Unit tests for how [`DesktopEntry`] names the program (MAINWIN-050).
//!
//! [`DesktopEntry`]: crate::DesktopEntry

use std::path::Path;

use proptest::prelude::*;

use crate::desktop_entry::quoted_program;

/// Returns the program that a desktop starts for the value `value` of the key `Exec`, or `None` when that is not exactly one quoted argument.
///
/// It undoes what the desktop entry specification asks for, in the order that a desktop does: the escapes of every string value, then the quotes of an
/// argument, then the percent sign of the field codes.
fn program_of(value: &str) -> Option<String> {
    let mut plain = String::new();
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        plain.push(match character {
            '\\' => match characters.next()? {
                '\\' => '\\',
                's' => ' ',
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            },
            other => other,
        });
    }
    let mut argument = String::new();
    let mut quoted = plain.strip_prefix('"')?.strip_suffix('"')?.chars();
    while let Some(character) = quoted.next() {
        argument.push(match character {
            '\\' => quoted.next().filter(|next| ['"', '`', '$', '\\'].contains(next))?,
            '"' | '`' | '$' => return None,
            '%' => quoted.next().filter(|next| *next == '%')?,
            other => other,
        });
    }
    Some(argument)
}

#[test]
fn quoted_program_when_the_path_is_unusual_should_be_read_back_by_a_desktop() {
    let names = [
        "/opt/rustide/rustide",
        "/opt/with space/rustide",
        "/opt/quote's/rustide",
        "/opt/dollar $HOME $(id)/rustide",
        "/opt/back`tick`/rustide",
        "/opt/percent %f 100%/rustide",
        "/opt/a;b&c|d#e/rustide",
        "/opt/~tilde/rustide",
        r"/opt/pipe\slash\\two\n/rustide",
        "/opt/double\"quote\"/rustide",
        "/opt/é ü 漢字/rustide",
        "/opt/-dash/rustide",
        "/opt/ ends with space. x /rustide",
    ];
    for name in names {
        // Act
        let value = quoted_program(Path::new(name)).expect("a desktop can start it");

        // Assert
        assert_eq!(program_of(&value).as_deref(), Some(name), "{value}");
    }
}

/// The two examples of the specification.
#[test]
fn quoted_program_when_the_path_has_a_backslash_or_a_dollar_sign_should_write_it_as_the_specification_says() {
    // Act
    let values = [r"/a\b", "/a$b"].map(|name| quoted_program(Path::new(name)));

    // Assert
    assert_eq!(values, [Some(r#""/a\\\\b""#.to_owned()), Some(r#""/a\\$b""#.to_owned())]);
}

#[test]
fn quoted_program_when_a_desktop_cannot_start_it_should_return_none() {
    for name in ["/opt/a=b/rustide", "/opt/line\nbreak/rustide", "/opt/tab\t/rustide", "/opt/return\r/rustide", ""] {
        // Act
        let value = quoted_program(Path::new(name));

        // Assert
        assert_eq!(value, None, "{name:?}");
    }
}

proptest! {
    #[test]
    fn quoted_program_when_the_path_is_any_text_should_be_read_back_or_refused(name in "\\PC{1,64}") {
        // Act
        let value = quoted_program(Path::new(&name));

        // Assert
        let is_refused = name.contains('=') || name.chars().any(char::is_control);
        prop_assert_eq!(value.and_then(|text| program_of(&text)), (!is_refused).then_some(name));
    }
}
