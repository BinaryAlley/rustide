//! Unit tests for reading the files of a commit or a stash.

use crate::{ChangeKind, CommitFile, RepositoryPath, commit_files::parse_name_status_z};

/// Returns the path with `name`.
fn path(name: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(name.as_bytes().to_vec())
}

/// Covers GITSTASH-026 and GITHISTORY-091: the files of a commit keep their letters, and a rename has its old path.
#[test]
fn parse_name_status_when_files_changed_should_give_each_its_letter_and_old_path() {
    // Arrange
    let listing = b"M\0a.txt\0A\0new.txt\0D\0gone.txt\0R100\0old.txt\0renamed.txt\0C75\0source.txt\0copy.txt\0";

    // Act
    let files = parse_name_status_z(listing).expect("the listing is well formed");

    // Assert
    let actual: Vec<(RepositoryPath, Option<RepositoryPath>, ChangeKind)> =
        files.iter().map(|file| (file.path.clone(), file.old_path.clone(), file.kind)).collect();
    let expected = vec![
        (path("a.txt"), None, ChangeKind::Modified),
        (path("copy.txt"), Some(path("source.txt")), ChangeKind::Copied),
        (path("gone.txt"), None, ChangeKind::Deleted),
        (path("new.txt"), None, ChangeKind::Added),
        (path("renamed.txt"), Some(path("old.txt")), ChangeKind::Renamed),
    ];
    assert_eq!(actual, expected);
    assert_eq!(files.iter().map(CommitFile::letter).collect::<Vec<_>>(), ["M", "A", "D", "A", "R"], "a copied file has the letter A (GITBASE-092)");
}

/// Covers the limits of reading a list of changed files: a listing Git did not make is a typed error and changes nothing.
#[test]
fn parse_name_status_when_the_listing_is_cut_off_should_return_an_error() {
    // Arrange
    let cases: [&[u8]; 3] = [b"R100\0only-one-path\0", b"Z\0a.txt\0", b"?"];

    for listing in cases {
        // Act
        let result = parse_name_status_z(listing);

        // Assert
        assert!(result.is_err(), "case: {listing:?}");
    }
}
