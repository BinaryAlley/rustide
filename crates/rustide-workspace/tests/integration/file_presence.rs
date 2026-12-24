//! Integration tests for [`FilePresence`] (SOLSTATE-023).

use std::path::PathBuf;

use rustide_workspace::{FilePresence, fixtures::SolutionOnDisk};

/// Covers SOLSTATE-023: a file that is gone differs from one whose drive is not there.
#[test]
fn of_when_a_file_is_there_gone_or_out_of_reach_should_tell_which() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/a.txt", "a");
    let mut cases = vec![
        ("a file", files.path("Shop/a.txt"), FilePresence::Present),
        ("no such file", files.path("Shop/b.txt"), FilePresence::Gone),
        ("no such folder", files.path("Shop/Missing/b.txt"), FilePresence::Gone),
        ("a file where its folder was", files.path("Shop/a.txt/b.txt"), FilePresence::Gone),
        ("a folder where the file was", files.path("Shop"), FilePresence::Gone),
    ];
    let missing_drive = ('D'..='Z').rev().map(|letter| PathBuf::from(format!(r"{letter}:\"))).find(|root| cfg!(windows) && !root.exists());
    cases.extend(missing_drive.map(|root| ("no such drive", root.join("Shop").join("a.txt"), FilePresence::Unreachable)));

    for (case, path, expected) in cases {
        // Act
        let presence = FilePresence::of(&path);

        // Assert
        assert_eq!(presence, expected, "case: {case}");
    }
}
