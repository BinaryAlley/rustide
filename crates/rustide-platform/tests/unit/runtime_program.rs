//! Unit tests for [`RuntimeProgram`](crate::RuntimeProgram).

use std::ffi::OsStr;

use crate::runtime_program::shown_name;

#[test]
fn shown_name_when_the_name_has_control_characters_should_return_one_line() {
    // Arrange
    let cases =
        [("ordinary", "My App.exe", "My App.exe"), ("other letters", "é𝄞", "é𝄞"), ("two lines", "a\r\nb\0\u{85}", "a\u{FFFD}\u{FFFD}b\u{FFFD}\u{FFFD}")];

    for (case, name, expected) in cases {
        // Act
        let shown = shown_name(OsStr::new(name));

        // Assert
        assert_eq!(shown, expected, "case: {case}");
    }
}
