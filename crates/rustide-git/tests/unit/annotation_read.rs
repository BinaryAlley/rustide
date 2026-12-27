//! Unit tests for [`read_lines`].

use std::io::ErrorKind;

use crate::annotation_read::{ToldLines, read_lines};

/// An id of a commit.
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// Returns what is read from `output`: of each group its first line, its number of lines, the author and the path.
fn groups_in(output: &[u8]) -> Result<Vec<(usize, usize, String, String)>, ErrorKind> {
    let mut groups = Vec::new();
    let taken = read_lines(&mut &*output, |told: &ToldLines, path| {
        groups.push((told.first_line, told.line_count, told.author.clone(), path.to_text()));
        Ok(())
    });
    taken.map(|()| groups).map_err(|error| error.kind())
}

#[test]
fn read_lines_when_the_path_is_quoted_and_the_name_is_not_valid_text_should_read_both() {
    // Arrange
    let output = [format!("{COMMIT} 3 5 2\nauthor J").as_bytes(), b"\xE9", b"rg\nsummary \nfilename \"a\\tb.txt\"\n"].concat();

    // Act
    let groups = groups_in(&output);

    // Assert
    assert_eq!(groups, Ok(vec![(4, 2, "J\u{FFFD}rg".to_owned(), "a\tb.txt".to_owned())]));
}

#[test]
fn read_lines_when_the_output_is_broken_should_fail_without_a_panic() {
    // Arrange
    let cases = [
        ("no header", "something else\n".to_owned(), ErrorKind::InvalidData),
        ("a line before the first", format!("{COMMIT} 0 0 1\nfilename a\n"), ErrorKind::InvalidData),
        ("a number that is too large", format!("{COMMIT} 1 99999999999999999999999 1\n"), ErrorKind::InvalidData),
        ("cut off", format!("{COMMIT} 1 1 1\nauthor A\n"), ErrorKind::UnexpectedEof),
        ("no name of a file", format!("{COMMIT} 1 1 1\nfilename \n"), ErrorKind::InvalidData),
        ("an open quotation mark", format!("{COMMIT} 1 1 1\nfilename \"a\n"), ErrorKind::InvalidData),
    ];

    for (case, output, expected) in cases {
        // Act
        let groups = groups_in(output.as_bytes());

        // Assert
        assert_eq!(groups, Err(expected), "case: {case}");
    }
}
