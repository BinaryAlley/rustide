//! Unit tests for [`RepositoryPath`].

use proptest::{collection, prelude::*};

use crate::RepositoryPath;

/// Returns the path with these bytes.
fn path(bytes: &[u8]) -> RepositoryPath {
    RepositoryPath::from_bytes(bytes.to_vec())
}

/// Covers GITBASE-090: a name that is valid text is its own text form; any other has the quoted form Git prints, so it can be named exactly.
#[test]
fn to_text_when_called_should_be_plain_for_text_and_quoted_for_anything_else() {
    // Arrange
    let cases: [(&[u8], &str); 8] = [
        (b"Customer.cs", "Customer.cs"),
        ("src/Ünïcode 文件.cs".as_bytes(), "src/Ünïcode 文件.cs"),
        (b"two\nlines.txt", "two\nlines.txt"),
        (b"back\\slash", "back\\slash"),
        (b"caf\xe9.txt", r#""caf\351.txt""#),
        (b"a\\\xff\n\"b", r#""a\\\377\n\"b""#),
        (b"\x01\xff", r#""\001\377""#),
        // A name that begins with a quotation mark would otherwise look like a quoted one.
        (b"\"q\".txt", r#""\"q\".txt""#),
    ];

    for (bytes, expected) in cases {
        // Act
        let text = path(bytes).to_text();

        // Assert
        assert_eq!(text, expected);
        assert_eq!(RepositoryPath::from_text(&text), Some(path(bytes)), "case: {expected}");
    }
}

/// An agent sends these as arguments.
#[test]
fn from_text_when_the_quoted_form_is_wrong_should_return_none() {
    // Arrange
    let cases = ["", "\"", "\"\"", "\"open", "\"a\"b\"", r#""a\""#, r#""\9""#, r#""\400""#, r#""\12""#, r#""\x41""#, "nul\0"];

    for text in cases {
        // Act
        let parsed = RepositoryPath::from_text(text);

        // Assert
        assert_eq!(parsed, None, "case: {text:?}");
    }
}

/// Covers GITBASE-090: what is shown to the user has a replacement character for what cannot be read.
#[test]
fn to_shown_text_when_the_name_is_not_valid_text_should_replace_what_cannot_be_read() {
    // Act
    let shown = [path(b"caf\xe9.txt").to_shown_text(), path(b"\"q\".txt").to_shown_text()];

    // Assert
    assert_eq!(shown, ["caf\u{fffd}.txt", "\"q\".txt"]);
}

#[test]
fn is_inside_when_folders_differ_should_compare_whole_names() {
    // Arrange
    let file = path(b"src/bin/out.txt");
    let cases: [(&[u8], bool); 6] =
        [(b"src", true), (b"src/bin", true), (b"src/bi", false), (b"src/bin/out.txt", false), (b"bin", false), (b"src/bin/out.txt/more", false)];

    for (folder, expected) in cases {
        // Act
        let is_inside = file.is_inside(&path(folder));

        // Assert
        assert_eq!(is_inside, expected, "folder: {}", path(folder).to_text());
    }
}

proptest! {
    #[test]
    fn from_text_when_given_the_text_form_should_return_the_same_path(bytes in collection::vec(1_u8..=255, 1..=64)) {
        // Arrange
        let original = RepositoryPath::from_bytes(bytes);

        // Act
        let parsed = RepositoryPath::from_text(&original.to_text());

        // Assert
        prop_assert_eq!(parsed, Some(original));
    }
}

/// Covers COMPARE-080: names are the same in either case of any letter that has just two, and no letter counts as a similar one.
#[test]
fn is_same_ignoring_case_when_letters_differ_should_go_by_their_case_alone() {
    let cases: [(&str, &[u8], &[u8], bool); 7] = [
        ("ASCII", b"src/Cart.cs", b"SRC/cart.cs", true),
        ("another letter", "\u{dc}bung.cs".as_bytes(), "\u{fc}bung.CS".as_bytes(), true),
        ("another alphabet", "\u{416}.cs".as_bytes(), "\u{436}.cs".as_bytes(), true),
        ("a letter without the dots", "\u{dc}bung.cs".as_bytes(), b"Ubung.cs", false),
        ("the sign for Kelvin", "\u{212a}.cs".as_bytes(), b"k.cs", false),
        ("a longer name", "\u{dc}b.cs".as_bytes(), "\u{fc}b.css".as_bytes(), false),
        ("no text", b"\xFFa.cs", b"\xFFA.cs", true),
    ];
    for (case, one, other, expected) in cases {
        let [one, other] = [one, other].map(|name| RepositoryPath::from_bytes(name.to_vec()));

        // Act
        let is_same = [one.is_same_ignoring_case(&other), other.is_same_ignoring_case(&one)];

        // Assert
        assert_eq!(is_same, [expected; 2], "case: {case}");
    }
}
