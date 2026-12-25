//! Unit tests for [`FileFingerprint`].

use crate::FileFingerprint;

#[test]
fn of_when_the_contents_differ_should_differ() {
    // Arrange
    let contents: [&[u8]; 5] = [b"", b"\0", b"text", b"texT", b"text\n"];

    for (index, content) in contents.iter().enumerate() {
        // Act
        let fingerprint = FileFingerprint::of(content);

        // Assert
        let equal: Vec<usize> = (0..contents.len()).filter(|other| FileFingerprint::of(contents[*other]) == fingerprint).collect();
        assert_eq!(equal, [index]);
    }
}

/// Covers OUTSIDE-040, "What decides is what the file holds": the content byte for byte, also where the text reads the same.
#[test]
fn of_when_the_content_differs_in_any_byte_should_be_another_fingerprint() {
    // Arrange
    let fingerprint = FileFingerprint::of(b"one\ntwo\n");

    for (content, is_same) in
        [(&b"one\ntwo\n"[..], true), (b"one\r\ntwo\r\n", false), (b"\xef\xbb\xbfone\ntwo\n", false), (b"one\ntwp\n", false), (b"one\ntwo", false), (b"", false)]
    {
        // Act
        let other = FileFingerprint::of(content);

        // Assert
        assert_eq!(other == fingerprint, is_same, "{content:?}");
    }
}

/// It is kept in files, so another version of Rustide has to find the same.
#[test]
fn of_when_called_should_give_the_same_as_in_every_other_run() {
    // Act
    let fingerprint = FileFingerprint::of(b"");

    // Assert
    assert_eq!((fingerprint.length(), fingerprint.checksum()), (0, 0x2D06_8005_38D3_94C2));
}
