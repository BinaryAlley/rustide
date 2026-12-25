//! Unit tests for [`ByteCursor`].

use crate::{byte_cursor::ByteCursor, trace_end::TraceEnd};

#[test]
fn variable_long_when_the_number_is_valid_should_return_it() {
    // Arrange
    let largest = [&[0xFF; 9][..], &[1]].concat();
    let cases: [(&[u8], u64); 5] = [(&[0], 0), (&[0x7F], 127), (&[0x80, 1], 128), (&[0xE5, 0x8E, 0x26], 624_485), (&largest, u64::MAX)];

    for (bytes, expected) in cases {
        // Act
        let number = ByteCursor::new(bytes).variable_long();

        // Assert
        assert_eq!(number, Ok(expected), "bytes: {bytes:?}");
    }
}

#[test]
fn variable_long_when_the_number_does_not_fit_should_return_unreadable() {
    // Arrange
    let one_bit_more = [&[0xFF; 9][..], &[2]].concat();
    let without_end = [0xFF; 100];
    let zeros_without_end = [0x80; 100];
    let cases: [&[u8]; 5] = [&[], &[0x80], &one_bit_more, &without_end, &zeros_without_end];

    for bytes in cases {
        // Act
        let number = ByteCursor::new(bytes).variable_long();

        // Assert
        assert!(matches!(number, Err(TraceEnd::Unreadable(_))), "bytes: {bytes:?}, {number:?}");
    }
}

#[test]
fn variable_number_when_the_number_is_at_its_limit_should_return_it_and_refuse_the_next() {
    // Act
    let numbers = [[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], [0x80, 0x80, 0x80, 0x80, 0x10]].map(|bytes| ByteCursor::new(&bytes).variable_number().ok());

    // Assert
    assert_eq!(numbers, [Some(u32::MAX), None]);
}

#[test]
fn text_when_called_should_return_what_stands_before_the_zero() {
    // Arrange
    let cases: [(&str, &[u8], Option<&str>); 4] = [
        ("empty", &[0, 0], Some("")),
        ("four bytes", &[0x34, 0xD8, 0x1E, 0xDD, 0, 0, 65, 0], Some("\u{1D11E}")),
        ("half a character", &[0x34, 0xD8, 0, 0], Some("\u{FFFD}")),
        ("without a zero", &[65, 0, 66], None),
    ];

    for (case, bytes, expected) in cases {
        // Act
        let text = ByteCursor::new(bytes).text().ok();

        // Assert
        assert_eq!(text.as_deref(), expected, "case: {case}");
    }
}

/// Covers MEMPROF-124: a count is checked against what is there before anything is done with it.
#[test]
fn entries_when_called_should_return_as_many_as_there_are_or_none() {
    // Arrange
    let cases = [(2, 2, Some(vec![vec![1, 2], vec![3, 4]])), (0, 2, Some(Vec::new())), (3, 2, None), (u32::MAX, 5, None), (u32::MAX, usize::MAX, None)];

    for (count, entry_length, expected) in cases {
        // Act
        let entries = ByteCursor::new(&[1, 2, 3, 4, 5]).entries(count, entry_length).ok().map(|entries| entries.map(<[u8]>::to_vec).collect::<Vec<_>>());

        // Assert
        assert_eq!(entries, expected, "{count} entries of {entry_length} bytes");
    }
}

#[test]
fn bytes_when_there_are_fewer_should_return_unreadable_and_read_none() {
    // Arrange
    let mut cursor = ByteCursor::new(&[1, 2]);

    // Act
    let results = [cursor.bytes(3), cursor.bytes(usize::MAX)].map(|result| result.is_err());

    // Assert
    assert_eq!(results, [true, true]);
    assert_eq!(cursor.short(), Ok(0x0201));
    assert!(cursor.is_at_end());
}
