//! Unit tests for the reading of committed files.

use std::fs;

use rustide_text::{EncodingDetection, TextEncoding};

use crate::{
    RepositoryPath, RepositoryReader,
    committed_file::{parse_tree_entry, read, resolve_path},
    fixtures::TestRepository,
};

/// Returns a repository with the file `Note.txt` committed, and the id of that commit.
fn repository_with_note() -> (TestRepository, String) {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\nb\nc\n").expect("the file is committed");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    (repository, commit)
}

/// Covers the shared behavior capability 22 and GITLINK-032: the committed text is read with the conversions of a checkout.
#[test]
fn read_when_a_file_has_an_ident_attribute_should_expand_it_as_a_checkout_does() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write(".gitattributes", "*.idt ident\n").expect("the attributes are written");
    repository.write("Id.idt", "$Id$\n").expect("the file is written");
    repository.git(["add", "--all"]).expect("the files are staged");
    repository.git(["commit", "--quiet", "--message", "ident"]).expect("the files are committed");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let program = repository.program();
    let path = RepositoryPath::from_bytes(b"Id.idt".to_vec());

    // Act
    let text = read(&program, &repository.folder(), &commit, (&path, EncodingDetection::default())).expect("the committed file is read");

    // Assert
    assert!(text.starts_with("$Id: "), "the filter expanded the keyword: {text:?}");
    assert!(text.ends_with(" $\n"), "the filter closed the keyword: {text:?}");
}

/// Covers GITLINK-030, GITLINK-032 and GITLINK-034: an exact committed path resolves to itself on every system, and a file that is not in the tree is not
/// found.
#[test]
fn resolve_path_when_the_path_is_exact_or_absent_should_find_only_the_committed_file() {
    // Arrange
    let (repository, commit) = repository_with_note();
    let program = repository.program();
    let path = RepositoryPath::from_bytes(b"Note.txt".to_vec());
    let absent = RepositoryPath::from_bytes(b"Absent.txt".to_vec());
    let missing_commit = "0000000000000000000000000000000000000000";
    let cases = [
        ("exact path", commit.as_str(), &path, Some(path.clone())),
        ("absent file", commit.as_str(), &absent, None),
        ("unknown commit", missing_commit, &path, None),
    ];

    for (case, used_commit, used_path, expected) in cases {
        // Act
        let resolved = resolve_path(&program, &repository.folder(), used_commit, used_path);

        // Assert
        assert_eq!(resolved, expected, "case: {case}");
    }
}

/// Covers GITLINK-030: where file names ignore letter case, another spelling of a path resolves to the committed tree's spelling, including in folders.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn resolve_path_when_the_letters_differ_in_case_should_return_the_trees_spelling() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Folder/Note.txt", "a\n").expect("the file is committed");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let program = repository.program();
    let path = RepositoryPath::from_bytes(b"folder/NOTE.TXT".to_vec());

    // Act
    let resolved = resolve_path(&program, &repository.folder(), &commit, &path);

    // Assert
    assert_eq!(resolved, Some(RepositoryPath::from_bytes(b"Folder/Note.txt".to_vec())));
}

/// Covers GITLINK-030 and COMPARE-080: letters outside of ASCII are no other than those in it, in the names of files and of folders.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn resolve_path_when_other_letters_than_ascii_differ_in_case_should_return_the_trees_spelling() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("\u{c4}pfel/\u{dc}bung.txt", "a\n").expect("the file is committed");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let path = |name: &str| RepositoryPath::from_bytes(name.as_bytes().to_vec());

    // Act
    let resolved = resolve_path(&repository.program(), &repository.folder(), &commit, &path("\u{e4}pfel/\u{fc}bung.txt"));

    // Assert
    assert_eq!(resolved, Some(path("\u{c4}pfel/\u{dc}bung.txt")));
}
/// Covers GITLINK-032: a committed file with a byte order mark is read as the editor reads it, without the mark and in its encoding.
#[test]
fn read_when_the_committed_file_has_a_byte_order_mark_should_return_the_decoded_text_without_it() {
    // Arrange
    let cases = [
        ("UTF-8 with a mark", [&[0xEF, 0xBB, 0xBF][..], b"a\nb\n"].concat()),
        ("UTF-16 little endian", [&[0xFF, 0xFE][..], b"a\x00\n\x00b\x00\n\x00"].concat()),
        ("UTF-16 big endian", [&[0xFE, 0xFF][..], b"\x00a\x00\n\x00b\x00\n"].concat()),
    ];

    for (case, bytes) in cases {
        let repository = TestRepository::new().expect("git works");
        fs::write(repository.path("Note.txt"), bytes).expect("the file is written");
        repository.git(["add", "--all"]).expect("the file is staged");
        repository.git(["commit", "--quiet", "--message", "bom"]).expect("the file is committed");
        let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
        let path = RepositoryPath::from_bytes(b"Note.txt".to_vec());

        // Act
        let text = read(&repository.program(), &repository.folder(), &commit, (&path, EncodingDetection::default())).expect("the committed file is read");

        // Assert
        assert_eq!(text, "a\nb\n", "case: {case}");
    }
}

/// Covers GITLINK-032: a committed file named as the tree stores it is read with the conversions of a checkout.
#[test]
fn read_committed_file_when_the_path_is_committed_should_read_its_text() {
    // Arrange
    let (repository, commit) = repository_with_note();
    let program = repository.program();
    let path = RepositoryPath::from_bytes(b"Note.txt".to_vec());

    // Act
    let text = program.read_committed_file(&repository.folder(), &commit, &path);

    // Assert
    assert_eq!(text, Some("a\nb\nc\n".to_owned()));
}

/// Covers GITLINK-030: reading a committed file under another spelling of its name finds the committed text where file names ignore letter case.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn read_committed_file_when_the_letters_differ_in_case_should_read_the_committed_text() {
    // Arrange
    let (repository, commit) = repository_with_note();
    let program = repository.program();
    let path = RepositoryPath::from_bytes(b"NOTE.TXT".to_vec());

    // Act
    let text = program.read_committed_file(&repository.folder(), &commit, &path);

    // Assert
    assert_eq!(text, Some("a\nb\nc\n".to_owned()));
}

/// Covers GITLINK-030: a tree record without a name or kind is not an entry that can be read.
#[test]
fn parse_tree_entry_when_a_record_is_not_an_entry_should_return_none() {
    // Arrange
    let cases: [&[u8]; 4] = [b"", b"100644 blob abc\tName.txt", b"100644 unknown abc\tName.txt", b"100644 blob abcName.txt\0"];

    for raw in cases {
        // Act
        let entry = parse_tree_entry(raw);

        // Assert
        assert!(entry.is_none(), "case: {raw:?}");
    }
}

/// Covers ENCODING-020 and ENCODING-021: the committed version of a JSON file is read as the document is, whatever the encoding of the system is.
#[test]
fn read_when_the_format_says_the_encoding_should_read_the_version_as_a_document_does() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), false);
    for (name, expected) in [("notes.json", "\u{e9}\n"), ("notes.txt", "\u{c3}\u{a9}\n")] {
        repository.commit_file(name, "\u{e9}\n").expect("the file is committed");
        let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
        let path = RepositoryPath::from_bytes(name.as_bytes().to_vec());

        // Act
        let text = read(&repository.program(), &repository.folder(), &commit, (&path, detection));

        // Assert
        assert_eq!(text.as_deref(), Some(expected), "{name}");
    }
}
