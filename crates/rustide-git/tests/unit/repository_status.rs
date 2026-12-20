//! Unit tests for [`RepositoryStatus`]: reading what `git status --porcelain=v2 --branch -z` prints, whose format Git documents.

use std::io::{self, BufReader, Read};

use crate::{ChangeKind, ChangeSection, ConflictKind, RepositoryPath, RepositorySnapshot, repository_status::RepositoryStatus};

/// The rest of an ordinary entry after its two letters.
const PLAIN: &str = "N... 100644 100644 100644 1111111111111111111111111111111111111111 2222222222222222222222222222222222222222";

/// The rest of an entry in conflict after its two letters.
const CONFLICTED: &str = "N... 100644 100644 100644 100644 1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 3333333333333333333333333333333333333333";

/// Reads `records`, each ended by a zero byte as Git writes them.
fn read(records: &[&str]) -> io::Result<RepositoryStatus> {
    let output: Vec<u8> = records.iter().flat_map(|record| record.bytes().chain([0])).collect();
    RepositoryStatus::read(output.as_slice())
}

/// A file as the tests compare it: path, old path, section and kind.
type File = (String, Option<String>, ChangeSection, ChangeKind);

/// Returns the files of `status` in their order.
fn files(status: &RepositoryStatus) -> Vec<File> {
    status.files.iter().map(|file| (file.path.to_text(), file.old_path.as_ref().map(RepositoryPath::to_text), file.section, file.kind)).collect()
}

#[test]
fn read_when_a_branch_follows_another_should_return_both_and_the_counts() {
    // Act
    let status = read(&["# branch.oid 1a2b3c4d", "# branch.head feature/cart-total", "# branch.upstream origin/feature/cart-total", "# branch.ab +120 -3"]);

    // Assert
    let status = status.expect("the output is complete");
    assert_eq!((status.commit.as_deref(), status.branch.as_deref()), (Some("1a2b3c4d"), Some("feature/cart-total")));
    assert_eq!(status.followed_branch.as_deref(), Some("origin/feature/cart-total"));
    assert_eq!(status.commit_counts.map(|counts| (counts.outgoing, counts.incoming)), Some((120, 3)));
    assert_eq!(files(&status), []);
}

#[test]
fn read_when_there_is_no_commit_no_branch_or_no_server_branch_should_say_so() {
    // Act
    let without_commit = read(&["# branch.oid (initial)", "# branch.head main"]).expect("the output is complete");
    let detached = read(&["# branch.oid 1a2b3c4d", "# branch.head (detached)"]).expect("the output is complete");
    let gone = read(&["# branch.oid 1a2b3c4d", "# branch.head main", "# branch.upstream origin/main"]).expect("the output is complete");

    // Assert
    assert_eq!((without_commit.commit.as_deref(), without_commit.branch.as_deref()), (None, Some("main")));
    assert_eq!((detached.commit.as_deref(), detached.branch.as_deref()), (Some("1a2b3c4d"), None));
    assert_eq!((gone.followed_branch.as_deref(), gone.commit_counts), (Some("origin/main"), None));
}

/// Covers GITCHANGES-049, GITCHANGES-050 and GITBASE-092: the first letter is the staged state and the second the one on disk.
#[test]
fn read_when_files_changed_should_list_them_in_their_sections() {
    // Arrange
    let staged = |kind| (ChangeSection::Staged, kind);
    let changes = |kind| (ChangeSection::Changes, kind);
    let cases: [(&str, &[(ChangeSection, ChangeKind)]); 12] = [
        (".M", &[changes(ChangeKind::Modified)]),
        ("M.", &[staged(ChangeKind::Modified)]),
        ("MM", &[staged(ChangeKind::Modified), changes(ChangeKind::Modified)]),
        ("A.", &[staged(ChangeKind::Added)]),
        ("AM", &[staged(ChangeKind::Added), changes(ChangeKind::Modified)]),
        ("AD", &[staged(ChangeKind::Added), changes(ChangeKind::Deleted)]),
        ("D.", &[staged(ChangeKind::Deleted)]),
        (".D", &[changes(ChangeKind::Deleted)]),
        (".A", &[changes(ChangeKind::Added)]),
        ("T.", &[staged(ChangeKind::Modified)]),
        (".T", &[changes(ChangeKind::Modified)]),
        ("MT", &[staged(ChangeKind::Modified), changes(ChangeKind::Modified)]),
    ];

    for (letters, expected) in cases {
        // Act
        let status = read(&[&format!("1 {letters} {PLAIN} folder/a file.txt")]).expect("the output is complete");

        // Assert
        let expected: Vec<File> = expected.iter().map(|(section, kind)| ("folder/a file.txt".to_owned(), None, *section, *kind)).collect();
        assert_eq!(files(&status), expected, "case: {letters}");
    }
}

#[test]
fn read_when_files_were_renamed_or_copied_should_name_where_they_came_from() {
    // Act
    let status = read(&[
        &format!("2 R. {PLAIN} R100 new name.txt"),
        "old name.txt",
        &format!("2 RM {PLAIN} R087 new.txt"),
        "old.txt",
        &format!("2 C. {PLAIN} C075 copy.txt"),
        "source.txt",
        &format!("2 .R {PLAIN} R100 unstaged.txt"),
        "before.txt",
    ])
    .expect("the output is complete");

    // Assert
    let from = |name: &str| Some(name.to_owned());
    assert_eq!(
        files(&status),
        [
            ("copy.txt".to_owned(), from("source.txt"), ChangeSection::Staged, ChangeKind::Copied),
            ("new name.txt".to_owned(), from("old name.txt"), ChangeSection::Staged, ChangeKind::Renamed),
            ("new.txt".to_owned(), from("old.txt"), ChangeSection::Staged, ChangeKind::Renamed),
            ("new.txt".to_owned(), None, ChangeSection::Changes, ChangeKind::Modified),
            ("unstaged.txt".to_owned(), from("before.txt"), ChangeSection::Changes, ChangeKind::Renamed),
        ]
    );
}

/// Covers GITCONFLICT-011.
#[test]
fn read_when_files_are_in_conflict_should_tell_the_kind() {
    // Arrange
    let cases = [
        ("UU", ConflictKind::BothModified),
        ("AA", ConflictKind::BothAdded),
        ("DD", ConflictKind::BothDeleted),
        ("UD", ConflictKind::DeletedByIncoming),
        ("DU", ConflictKind::DeletedByCurrent),
        ("AU", ConflictKind::AddedByCurrent),
        ("UA", ConflictKind::AddedByIncoming),
    ];

    for (letters, expected) in cases {
        // Act
        let status = read(&[&format!("u {letters} {CONFLICTED} a.txt")]).expect("the output is complete");

        // Assert
        assert_eq!(files(&status), [("a.txt".to_owned(), None, ChangeSection::Unmerged, ChangeKind::InConflict(expected))], "case: {letters}");
    }
}

/// Covers GITBASE-007: a submodule is one changed item, whatever changed in it.
#[test]
fn read_when_a_submodule_changed_should_list_it_as_one_modified_item() {
    // Arrange
    let cases = ["SC..", "S.M.", "S..U", "SCMU"];

    for submodule in cases {
        // Act
        let status = read(&[&format!("1 .M {} library", PLAIN.replace("N...", submodule))]).expect("the output is complete");

        // Assert
        assert_eq!(files(&status), [("library".to_owned(), None, ChangeSection::Changes, ChangeKind::Modified)], "case: {submodule}");
    }
}

/// Covers GITCHANGES-092: the order is that of the paths' bytes, not the one in which Git prints the kinds of entries, and then that of the sections.
#[test]
fn read_when_entries_come_in_any_order_should_sort_them_by_path_and_section() {
    // Act
    let status =
        read(&[&format!("1 MM {PLAIN} b.txt"), &format!("1 M. {PLAIN} a/z.txt"), &format!("u UU {CONFLICTED} a.txt"), "? a-new.txt", "? B.txt", "? é.txt"])
            .expect("the output is complete");

    // Assert
    let order: Vec<(String, ChangeSection)> = status.files.iter().map(|file| (file.path.to_text(), file.section)).collect();
    let expected = [
        ("B.txt", ChangeSection::Changes),
        ("a-new.txt", ChangeSection::Changes),
        ("a.txt", ChangeSection::Unmerged),
        ("a/z.txt", ChangeSection::Staged),
        ("b.txt", ChangeSection::Staged),
        ("b.txt", ChangeSection::Changes),
        ("é.txt", ChangeSection::Changes),
    ];
    assert_eq!(order, expected.map(|(path, section)| (path.to_owned(), section)));
}

/// Covers GITBASE-013 and GITLINK-020: ignored folders are kept up to a limit, and ignored files are kept apart from them.
#[test]
fn read_when_folders_are_ignored_should_keep_a_limited_number_of_them() {
    // Arrange
    let many: Vec<String> = (0..RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS * 2).map(|number| format!("! out{number}/")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();

    // Act
    let few = read(&["! bin/", "! notes.log", "! src/obj/"]).expect("the output is complete");
    let limited = read(&many).expect("the output is complete");

    // Assert
    let folders: Vec<String> = few.ignored_folders.iter().map(RepositoryPath::to_text).collect();
    assert_eq!(folders, ["bin", "src/obj"]);
    assert_eq!(files(&few), []);
    assert_eq!(limited.ignored_folders.len(), RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS);
}

/// A later version of Git may print more; its documentation asks readers to ignore headers they do not know.
#[test]
fn read_when_there_are_unknown_headers_should_ignore_them() {
    // Act
    let status = read(&["# branch.head main", "# stash 3", "# something.new with words", "? a.txt"]).expect("the output is complete");

    // Assert
    assert_eq!((status.branch.as_deref(), status.files.len()), (Some("main"), 1));
}

/// Wrong output must never be taken for a repository without changes (GITCHANGES-011).
#[test]
fn read_when_the_output_is_broken_should_fail() {
    // Arrange
    let without_end = format!("1 .M {PLAIN} a.txt");
    let cases: [(&str, Vec<u8>); 9] = [
        ("an entry without its end", without_end.into_bytes()),
        ("an entry without a path", format!("1 .M {PLAIN}\0").into_bytes()),
        ("an entry with an empty path", format!("1 .M {PLAIN} \0").into_bytes()),
        ("a rename without the old name", format!("2 R. {PLAIN} R100 new.txt\0").into_bytes()),
        ("letters that mean nothing", format!("1 XY {PLAIN} a.txt\0").into_bytes()),
        ("conflict letters that mean nothing", format!("u MM {CONFLICTED} a.txt\0").into_bytes()),
        ("an unknown kind of entry", b"9 a.txt\0".to_vec()),
        ("counts that are no numbers", b"# branch.ab +x -y\0".to_vec()),
        ("text that is no status", b"fatal: something is wrong\n".to_vec()),
    ];

    for (case, output) in cases {
        // Act
        let status = RepositoryStatus::read(output.as_slice());

        // Assert
        assert!(matches!(&status, Err(error) if error.kind() == io::ErrorKind::InvalidData), "case: {case}: {status:?}");
    }
}

#[test]
fn read_when_the_output_cannot_be_read_should_return_that_error() {
    /// Fails at once, like a pipe whose program is gone.
    struct BrokenPipe;

    impl Read for BrokenPipe {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    // Act
    let status = RepositoryStatus::read(BufReader::new(BrokenPipe));

    // Assert
    assert!(matches!(&status, Err(error) if error.kind() == io::ErrorKind::BrokenPipe), "{status:?}");
}

/// Covers GITBASE-020.
#[test]
fn read_when_100_000_files_changed_should_list_them_all() {
    // Arrange
    let count = 100_000;
    let output: Vec<u8> = (0..count).rev().flat_map(|number| format!("1 .M {PLAIN} folder{}/{number:06}.txt\0", number % 100).into_bytes()).collect();

    // Act
    let status = RepositoryStatus::read(output.as_slice()).expect("the output is complete");

    // Assert
    assert_eq!(status.files.len(), count);
    assert!(status.files.is_sorted_by(|earlier, later| earlier.path < later.path));
}

/// Covers GITLINK-020: ignored files that Git names one by one are kept apart from the ignored folders, sorted by path.
#[test]
fn read_when_files_are_ignored_should_keep_them_sorted_apart_from_the_folders() {
    // Act
    let status = read(&["! src/obj/", "! z.log", "! a.log", "! bin/"]).expect("the output is complete");

    // Assert
    let ignored_files: Vec<String> = status.ignored_files.iter().map(RepositoryPath::to_text).collect();
    let folders: Vec<String> = status.ignored_folders.iter().map(RepositoryPath::to_text).collect();
    assert_eq!(ignored_files, ["a.log", "z.log"]);
    assert_eq!(folders, ["bin", "src/obj"]);
    assert_eq!(files(&status), []);
}
