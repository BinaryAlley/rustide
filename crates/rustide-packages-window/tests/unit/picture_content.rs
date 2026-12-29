//! Unit tests for the Base64 of pictures.

use crate::picture_content::decode_base64;

/// Covers NUGET-052: a picture arrives as the bytes that it had, whatever its length.
#[test]
fn decode_base64_when_the_text_is_base64_should_return_the_bytes() {
    // Arrange
    let cases: [(&str, &[u8]); 6] =
        [("", b""), ("Zg==", b"f"), ("Zm8=", b"fo"), ("Zm9v", b"foo"), ("Zm9vYmFy", b"foobar"), ("//79+w==", &[0xFF, 0xFE, 0xFD, 0xFB])];

    for (text, expected) in cases {
        // Act
        let decoded = decode_base64(text);

        // Assert
        assert_eq!(decoded.as_deref(), Some(expected), "{text}");
    }
}

/// Covers NUGET-066: what is no Base64 is no picture.
#[test]
fn decode_base64_when_the_text_is_something_else_should_return_none() {
    // Arrange
    let texts = ["Zm9 v", "Zm-_", "Z=9v", "\u{e4}"];

    for text in texts {
        // Act
        let decoded = decode_base64(text);

        // Assert
        assert_eq!(decoded, None, "{text}");
    }
}
