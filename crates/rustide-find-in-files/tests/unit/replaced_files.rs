//! Unit tests for [`ReplacedFiles`].

use std::path::PathBuf;

use serde_json::json;

use crate::replaced_files::{ReplacedFiles, UnwrittenFile};

/// Returns what was done in `file_count` files with `replacement_count` matches, while `unwritten_count` files were left as they are.
fn done(replacement_count: u64, file_count: u64, unwritten_count: u64) -> ReplacedFiles {
    ReplacedFiles { replacement_count, file_count, unwritten_count, unwritten_files: Vec::new() }
}

/// Covers FINDFILES-051 and FINDFILES-053: the numbers with the right forms of the words, what could not be changed, and that it was stopped.
#[test]
fn message_when_called_should_say_what_was_done_and_what_was_not() {
    for (files, was_stopped, expected) in [
        (done(0, 0, 0), false, "Nothing was replaced."),
        (done(1, 1, 0), false, "Replaced 1 match in 1 file."),
        (done(5, 2, 0), false, "Replaced 5 matches in 2 files."),
        (done(5, 2, 1), false, "Replaced 5 matches in 2 files. 1 file could not be changed."),
        (done(0, 0, 3), false, "Nothing was replaced. 3 files could not be changed."),
        (done(5, 2, 0), true, "Replaced 5 matches in 2 files. The replacement was stopped."),
    ] {
        // Act
        let message = files.message(was_stopped);

        // Assert
        assert_eq!(message, expected);
    }
}

/// Covers FINDFILES-057: the files that could not be changed stay named in their order.
#[test]
fn add_when_more_comes_should_count_and_name_all_of_it() {
    // Arrange
    let unwritten = |name: &str| UnwrittenFile { path: PathBuf::from(name), reason: "It is write-protected.".to_owned() };
    let mut files = ReplacedFiles { unwritten_files: vec![unwritten("a")], ..done(3, 1, 1) };

    // Act
    files.add(ReplacedFiles { unwritten_files: vec![unwritten("b")], ..done(4, 2, 5) });

    // Assert
    assert_eq!((files.replacement_count, files.file_count, files.unwritten_count), (7, 3, 6));
    assert_eq!(files.unwritten_to_json(), json!([{ "path": "a", "reason": "It is write-protected." }, { "path": "b", "reason": "It is write-protected." }]));
}
