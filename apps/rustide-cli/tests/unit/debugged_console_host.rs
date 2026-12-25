//! Unit tests of what the console window of a debugged program says at the end.

use super::{CLOSING_OPTION, closing_words};

/// Covers DEBUGRUN-142: the number of the process and the exit code, also in hexadecimal digits, are said as far as they are known.
#[test]
fn closing_words_when_called_should_say_what_is_known_of_the_program() {
    for (process_id, exit_code, expected) in [
        (Some(4711), Some(3), "The program (process 4711) has ended with exit code 3 (0x3)."),
        (Some(4711), None, "The program (process 4711) has ended."),
        (None, Some(-1), "The program has ended with exit code -1 (0xffffffff)."),
        (None, Some(-1_073_741_510), "exit code -1073741510 (0xc000013a)."),
        (None, Some(3_221_225_786), "exit code 3221225786 (0xc000013a)."),
        (None, None, "The program has ended."),
    ] {
        // Act
        let words = closing_words(process_id, exit_code);

        // Assert
        assert!(words.contains(expected), "{words}");
        assert!(words.contains(CLOSING_OPTION) && words.contains("Any key"), "{words}");
    }
}
