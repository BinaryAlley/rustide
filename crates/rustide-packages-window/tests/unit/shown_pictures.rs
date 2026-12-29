//! Unit tests for the pictures of packages.

use super::*;

/// Returns the beginning of a PNG picture that says it is `width` wide and `height` tall.
fn png(width: u32, height: u32) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes()].concat()
}

/// Covers NUGET-082.
#[test]
fn picture_size_when_a_picture_names_its_size_should_return_it() {
    // A part that is skipped, a filling byte, and the frame: its length, the precision, the height and the width.
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xFF, 0xC0, 0, 17, 8, 0, 64, 1, 0];
    let cases = [("png", PackageIconFormat::Png, png(128, 70_000), (128, 70_000)), ("jpeg", PackageIconFormat::Jpeg, jpeg.to_vec(), (256, 64))];
    for (name, format, bytes, expected) in cases {
        // Act
        let size = picture_size(format, &bytes);

        // Assert
        assert_eq!(size, Some(expected), "{name}");
    }
}

/// Covers NUGET-082: what does not say how large it is, is not drawn, whatever its bytes are.
#[test]
fn picture_size_when_the_bytes_are_broken_should_return_none() {
    let cases: [(&str, PackageIconFormat, &[u8]); 7] = [
        ("nothing", PackageIconFormat::Png, b""),
        ("only the signature", PackageIconFormat::Png, b"\x89PNG\r\n\x1a\n"),
        ("another format", PackageIconFormat::Png, &[0xFF, 0xD8, 0xFF, 0xC0]),
        ("no picture", PackageIconFormat::Jpeg, b"text"),
        ("a part without a length", PackageIconFormat::Jpeg, &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xC0]),
        ("a part that is longer than the file", PackageIconFormat::Jpeg, &[0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xFF, 1]),
        ("a frame that is cut off", PackageIconFormat::Jpeg, &[0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8]),
    ];
    for (name, format, bytes) in cases {
        // Act
        let size = picture_size(format, bytes);

        // Assert
        assert_eq!(size, None, "{name}");
    }
}
