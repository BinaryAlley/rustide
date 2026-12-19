//! Unit tests for [`OperationFiles`].

use std::{fs, io};

use tempfile::TempDir;

use crate::{OngoingOperationKind, OperationStep, operation_files::OperationFiles};

/// The id of a commit.
const COMMIT: &str = "1111111111111111111111111111111111111111";

/// Makes a folder with files of these names and texts.
///
/// # Errors
///
/// Returns why a file could not be written.
fn folder_with(files: &[(&str, &str)]) -> io::Result<TempDir> {
    let folder = TempDir::new()?;
    for (name, text) in files {
        let path = folder.path().join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
    }
    Ok(folder)
}

/// Covers GITCONFLICT-001.
#[test]
fn read_when_a_rebase_applies_a_single_commit_should_return_the_rebase() {
    // Arrange
    let rebase = [
        ("rebase-merge/head-name", "refs/heads/topic\n"),
        ("rebase-merge/msgnum", "2\n"),
        ("rebase-merge/end", "5\n"),
        ("rebase-merge/onto", COMMIT),
        ("CHERRY_PICK_HEAD", COMMIT),
    ];
    let folder = folder_with(&rebase).expect("the folder is writable");

    // Act
    let files = OperationFiles::read(folder.path());

    // Assert
    let expected = OperationFiles {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 2, count: 5 }),
        current_branch: Some("topic".to_owned()),
        current_commit: None,
        incoming_commit: COMMIT.to_owned(),
    };
    assert_eq!(files, Some(expected));
}

/// A merge of several branches notes one commit on each line.
#[test]
fn read_when_several_branches_are_merged_should_return_the_first() {
    // Arrange
    let folder = folder_with(&[("MERGE_HEAD", &format!("{COMMIT}\n{}\n", COMMIT.replace('1', "2")))]).expect("the folder is writable");

    // Act
    let files = OperationFiles::read(folder.path());

    // Assert
    assert_eq!(files.map(|read| (read.kind, read.incoming_commit)), Some((OngoingOperationKind::Merge, COMMIT.to_owned())));
}

/// Applying patches uses a folder of a rebase without being one. The others are what a repository from an unknown source can hold; what they say must never
/// become an argument for Git.
#[test]
fn read_when_the_files_are_no_operation_should_return_none() {
    // Arrange
    let cases: [(&str, &[(&str, &str)]); 6] = [
        ("nothing", &[]),
        ("patches", &[("rebase-apply/applying", ""), ("rebase-apply/next", "1"), ("rebase-apply/last", "2")]),
        ("an option", &[("MERGE_HEAD", "--an-option-that-is-as-long-as-the-id-of-a-commit\n")]),
        ("no text", &[("REVERT_HEAD", "")]),
        ("a short id", &[("CHERRY_PICK_HEAD", "1111111\n")]),
        ("a rebase onto nothing", &[("rebase-merge/head-name", "refs/heads/topic\n"), ("rebase-merge/onto", "main")]),
    ];

    for (case, files) in cases {
        let folder = folder_with(files).expect("the folder is writable");

        // Act
        let read = OperationFiles::read(folder.path());

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}
