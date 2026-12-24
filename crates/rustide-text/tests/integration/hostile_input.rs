//! Hostile-input tests for `rustide-text`: files and offsets that no well-behaved caller produces.

use std::{borrow::Cow, sync::atomic::AtomicBool};

use rustide_text::{
    Bias, ByteOffset, CodingConventions, ComparedSide, ConventionFile, LineIndex, TextBuffer, TextComparison, TextEdit, TextEncoding, TextError, TextSnapshot,
    TextVersion, WhiteSpaceAtEnds,
};

/// Covers CONVENTION-071: patterns that take ages when every way to match is tried by itself. The test ends, and an ordinary section before them counts.
#[test]
fn apply_to_when_patterns_are_made_to_take_long_should_come_to_an_end() {
    // Arrange
    let path = "a/".repeat(2_000);
    let patterns = [
        "{".repeat(1_024),
        "{,".repeat(512),
        format!("{}{}", "{a,".repeat(200), "}".repeat(200)),
        "**/".repeat(341),
        "**a".repeat(341),
        "*a".repeat(512),
        "*{a,aa,a,}".repeat(100),
        "**{1..99999999999999999999}".repeat(37),
        "[".repeat(1_024),
        "\\".repeat(1_023),
    ];

    for pattern in patterns {
        let mut conventions = CodingConventions::default();
        let text = format!("[*]\ntab_width = 7\n[{pattern}b]\nindent_size = 3\n");

        // Act
        ConventionFile::parse(text.as_bytes()).apply_to(&format!("{path}c"), &mut conventions);

        // Assert
        assert_eq!((conventions.tab_size(), conventions.indent_size()), (Some(7), None), "{pattern}");
    }
}

/// Covers CONVENTION-071: what is left when the work is used up does not count, and is counted.
#[test]
fn apply_to_when_there_are_thousands_of_costly_sections_should_leave_the_last_ones_out() {
    // Arrange
    let costly = format!("[{}b]\nindent_size = 3\n", "**a".repeat(300)).repeat(1_000);
    let text = format!("[*]\ntab_width = 7\n{costly}[*]\ntab_width = 8\n");
    let mut conventions = CodingConventions::default();

    // Act
    let left_out = ConventionFile::parse(text.as_bytes()).apply_to(&"a".repeat(2_000), &mut conventions);

    // Assert
    assert_eq!(conventions.tab_size(), Some(7));
    assert!((1..1_002).contains(&left_out), "{left_out}");
}

/// Covers CONVENTION-071: a large file as people write them stays far below the limit.
#[test]
fn apply_to_when_there_are_thousands_of_ordinary_sections_should_use_them_all() {
    // Arrange
    let sections: String = (0..5_000_u32).map(|number| ["[*.{x", &number.to_string(), ",y}]\nindent_size = 3\n"].concat()).collect();
    let mut conventions = CodingConventions::default();

    // Act
    let left_out =
        ConventionFile::parse(format!("{sections}[*.cs]\nindent_size = 5\n").as_bytes()).apply_to("source/library/models/customer.cs", &mut conventions);

    // Assert
    assert_eq!((left_out, conventions.indent_size()), (0, Some(5)));
}

#[test]
fn decode_when_bytes_are_truncated_or_invalid_should_return_a_typed_error() {
    // Arrange
    let cases: [&[u8]; 4] = [&[0xE4, 0xB8], &[0xFF, 0xFE, 0x41], &[0xFE, 0xFF, 0xDC, 0x00], &[0x80; 16]];

    for bytes in cases {
        // Act
        let decoded = TextEncoding::decode(bytes);

        // Assert
        assert!(matches!(decoded, Err(TextError::InvalidUtf8 { .. } | TextError::InvalidUtf16)), "bytes: {bytes:?} gave {decoded:?}");
    }
}

#[test]
fn apply_when_offsets_are_at_the_maximum_should_fail_without_changing_the_buffer() {
    // Arrange
    let mut buffer = TextBuffer::new("text");

    // Act
    let result = buffer.apply(&[TextEdit::insert(ByteOffset::new(usize::MAX), "x")]);

    // Assert
    assert!(matches!(result, Err(TextError::OutOfBounds { .. })), "{result:?}");
    assert_eq!((buffer.version(), buffer.snapshot().to_text()), (TextVersion::default(), "text".to_owned()));
}

#[test]
fn line_text_when_text_has_nul_combining_and_four_byte_characters_and_mixed_breaks_should_keep_them() {
    // Arrange
    let buffer = TextBuffer::new("a\0\u{1d11e}e\u{301}\r\n\u{feff}x\ry\n");
    let snapshot = buffer.snapshot();

    // Act
    let lines: Vec<String> = (0..snapshot.line_count()).filter_map(|line| snapshot.line_text(LineIndex::new(line)).map(Cow::into_owned)).collect();

    // Assert
    assert_eq!(lines, ["a\0\u{1d11e}e\u{301}", "\u{feff}x", "y", ""]);
}

#[test]
fn line_text_when_one_line_is_a_megabyte_should_return_all_of_it() {
    // Arrange
    let long_line = "x".repeat(1 << 20);
    let mut buffer = TextBuffer::new(&long_line);

    // Act
    let snapshot = buffer.apply(&[TextEdit::insert(ByteOffset::new(1 << 19), "\n")]).expect("the middle is a boundary");

    // Assert
    assert_eq!(snapshot.line_length(LineIndex::new(0)), Some(ByteOffset::new(1 << 19)));
    assert_eq!(snapshot.line_length(LineIndex::new(1)), Some(ByteOffset::new(1 << 19)));
    assert_eq!(buffer.map_offset(ByteOffset::new(1 << 20), TextVersion::default(), Bias::Left), Ok(ByteOffset::new((1 << 20) + 1)));
}

/// Covers COMPARE-003 and COMPARE-007 for texts that nobody writes: whatever they hold, there is a result, and very long lines have no marks.
#[test]
fn try_new_when_texts_are_strange_should_still_compare_them() {
    // Arrange
    let long = "word ".repeat(200_000);
    let cases = [
        ("a line of a megabyte", format!("{long}one"), format!("{long}two"), 1, 0),
        ("characters of all kinds", "a\0 \u{1d11e}e\u{301}\r\n\u{feff}x\ry".to_owned(), "a\0 \u{1d11e}e\u{300}\n\u{feff}x\ny".to_owned(), 1, 1),
        ("a byte order mark", "\u{feff}a".to_owned(), "a".to_owned(), 1, 1),
        ("nothing against line breaks", String::new(), "\r\n\r\n".to_owned(), 1, 0),
    ];
    for (case, left, right, difference_count, mark_count) in cases {
        let (left, right) = (TextSnapshot::new(&left, TextVersion::default()), TextSnapshot::new(&right, TextVersion::default()));

        // Act
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");

        // Assert
        let marks = comparison.changed_words(ComparedSide::Left, LineIndex::default());
        assert_eq!((comparison.difference_count(), marks.len()), (difference_count, mark_count), "{case}");
    }
}
