//! Unit tests for what the language host is asked to format and what its answer makes of a text.

use rustide_host_protocol::{DocumentChange, FormatLineEnding, FormatScope, FormatStyle, Utf16Offset};
use rustide_language::{FormattedCode, FormattingScope, FormattingStyle, LanguageServiceError};
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextSnapshot, TextVersion};

use crate::formatting_answer::{formatted_code, scope_of, style_of};

/// A text whose offsets in bytes and in UTF-16 code units differ: `a` is byte 10 and unit 7.
const TEXT: &str = "// é𝄞\na  =1;\n";

/// Returns the byte and the UTF-16 code unit at which `a` is in [`TEXT`].
///
/// # Errors
///
/// Returns that it is not there.
fn place_of_name() -> Result<(usize, u32), String> {
    let (before, _) = TEXT.split_once('a').ok_or("the text has no name")?;
    Ok((before.len(), u32::try_from(before.encode_utf16().count()).map_err(|error| error.to_string())?))
}

/// Returns [`TEXT`] in version 4.
fn snapshot() -> TextSnapshot {
    TextSnapshot::new(TEXT, TextVersion::new(4))
}

/// Returns the change of the host that puts `text` in the place of the units from `start` to `end`.
fn change(start: u32, end: u32, text: &str) -> DocumentChange {
    DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: text.to_owned() }
}

/// Covers FORMAT-019.
#[test]
fn scope_of_when_offsets_are_in_bytes_should_give_them_in_units() {
    // Arrange
    let snapshot = snapshot();
    let (start, first) = place_of_name().expect("the text has it");
    let bytes = ByteOffset::new(start)..ByteOffset::new(start + 6);
    let cases = [
        (FormattingScope::Document, FormatScope::Document),
        (FormattingScope::Range(bytes.clone()), FormatScope::Range { start: Utf16Offset::new(first), end: Utf16Offset::new(first + 6) }),
        (FormattingScope::Pasted(bytes.clone()), FormatScope::Pasted { start: Utf16Offset::new(first), end: Utf16Offset::new(first + 6) }),
        (FormattingScope::Typed { character: ';', end: bytes.end }, FormatScope::Typed { character: ';', end: Utf16Offset::new(first + 6) }),
    ];

    for (scope, expected) in cases {
        // Act
        let asked = scope_of(&snapshot, &scope);

        // Assert
        assert_eq!(asked, expected);
    }
}

/// Covers FORMAT-019: the sizes that are sent are always ones that the host takes.
#[test]
fn style_of_when_a_size_is_out_of_the_limits_should_send_the_nearest() {
    // Arrange
    let cases = [
        (0, 1, LineEnding::LineFeed, FormatLineEnding::LineFeed),
        (3, 3, LineEnding::CarriageReturnLineFeed, FormatLineEnding::CarriageReturnLineFeed),
        (64, 64, LineEnding::CarriageReturn, FormatLineEnding::CarriageReturn),
        (usize::MAX, 64, LineEnding::LineFeed, FormatLineEnding::LineFeed),
    ];

    for (size, expected, line_ending, expected_ending) in cases {
        for uses_tabs in [false, true] {
            // Act
            let sent = style_of(FormattingStyle { indent_size: size, tab_size: size, uses_tabs, line_ending });

            // Assert
            assert_eq!(sent, FormatStyle { indent_size: expected, tab_size: expected, uses_tabs, line_ending: expected_ending }, "{size}");
        }
    }
}

/// Covers FORMAT-020 and FORMAT-022: edits that change white space only are taken, in bytes of the version asked about.
#[test]
fn formatted_code_when_only_white_space_changes_should_return_the_edits_in_bytes() {
    // Arrange
    let snapshot = snapshot();
    let (name, unit) = place_of_name().expect("the text has it");

    // Act
    let formatted = formatted_code(&snapshot, vec![change(unit + 1, unit + 3, " "), change(unit + 3, unit + 5, "=\t1")]);

    // Assert
    let edit = |start: usize, end: usize, text: &str| TextEdit::new(ByteOffset::new(name + start)..ByteOffset::new(name + end), text);
    assert_eq!(formatted, Ok(FormattedCode { version: TextVersion::new(4), edits: vec![edit(1, 3, " "), edit(3, 5, "=\t1")] }));
    assert_eq!(formatted_code(&snapshot, Vec::new()), Ok(FormattedCode { version: TextVersion::new(4), edits: Vec::new() }));
}

/// Covers FORMAT-022: one wrong edit is enough to refuse the answer, and the reason says where it is.
#[test]
fn formatted_code_when_an_edit_is_wrong_should_say_which() {
    // Arrange
    let snapshot = snapshot();
    let cases = [
        ("behind the text", change(90, 91, " "), "90..91"),
        ("inside a character", change(5, 5, " "), "5..5"),
        ("before the one before it", change(0, 0, "\n"), "0..0"),
        ("more than white space", change(7, 8, "b"), "7..8"),
    ];

    for (case, wrong, place) in cases {
        // Act
        let refused = formatted_code(&snapshot, vec![change(2, 3, "\t"), wrong]);

        // Assert
        assert!(matches!(&refused, Err(LanguageServiceError::Failed { message }) if message.contains(place)), "{case}: {refused:?}");
    }
}
