//! Integration tests for [`CommittedVersion`], as the installed Git tells it (GITLINK-027).

use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rustide_git::{CommittedVersion, GitProgram, RepositoryPath, RepositoryReader, fixtures::TestRepository};
use rustide_text::{EncodingDetection, LineEnding, TextEncoding};
use rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES;
use rustide_workspace::TextFile;

/// A file that is a text: its name, what it holds on the disk, and its text, encoding and line ending.
type TextCase = (&'static str, &'static [u8], &'static str, TextEncoding, Option<LineEnding>);

/// Returns a repository whose only commit has `files`, each with its name and what it holds on the disk.
///
/// # Errors
///
/// Returns why Git could not make the commit.
fn repository_with(files: &[(&str, &[u8])]) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    for (name, bytes) in files {
        repository.write(name, "")?;
        fs::write(repository.path(name), bytes)?;
    }
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--date", "2001-02-03T04:05:06Z", "--message", "files"])?;
    Ok(repository)
}

/// Returns what the installed Git tells of the file `name` in the commit that is checked out.
fn version_in(repository: &TestRepository, name: &str) -> CommittedVersion {
    let path = RepositoryPath::from_bytes(name.as_bytes().to_vec());
    repository.program().read_committed_version(&repository.folder(), "HEAD", &path, EncodingDetection::default(), MAXIMUM_CHANGE_MARK_BYTES)
}

/// Returns when the commit that is checked out was made.
fn date_of_commit(repository: &TestRepository) -> Option<SystemTime> {
    let seconds = repository.git(["show", "--no-patch", "--format=%ct", "HEAD"]).ok()?.parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// Returns the size of something with `length` bytes.
fn size(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// Covers GITLINK-027 and COMPARE-061: a text is told with its encoding, its byte order mark, its line breaks and its size, and with the date of the commit,
/// which is not that of its author.
#[test]
fn read_committed_version_when_it_is_a_text_should_tell_the_text_as_it_is_stored() {
    // Arrange
    let cases: [TextCase; 6] = [
        ("Plain.txt", b"a\nb\n", "a\nb\n", TextEncoding::Utf8, Some(LineEnding::LineFeed)),
        ("Marked.txt", b"\xEF\xBB\xBFa\nb\n", "a\nb\n", TextEncoding::Utf8WithByteOrderMark, Some(LineEnding::LineFeed)),
        ("Wide.txt", b"\xFF\xFEa\0\n\0", "a\n", TextEncoding::Utf16LittleEndian, Some(LineEnding::LineFeed)),
        ("Windows.txt", b"a\r\nb\r\n", "a\r\nb\r\n", TextEncoding::Utf8, Some(LineEnding::CarriageReturnLineFeed)),
        ("Line.txt", b"a", "a", TextEncoding::Utf8, None),
        ("Empty.txt", b"", "", TextEncoding::Utf8, None),
    ];
    let files = cases.map(|(name, bytes, ..)| (name, bytes));
    let repository = repository_with(&files).expect("git works");
    let date = date_of_commit(&repository);
    assert!(date > UNIX_EPOCH.checked_add(Duration::from_secs(1_000_000_000)), "the commit was made now: {date:?}");

    for (name, bytes, text, encoding, line_ending) in cases {
        // Act
        let version = version_in(&repository, name);

        // Assert
        let file = TextFile { text: text.to_owned(), encoding, line_ending };
        assert_eq!(version, CommittedVersion::Text { file, size: size(bytes.len()), date }, "case: {name}");
    }
}

/// Covers GITLINK-027 and ENCODING-020: whether something is a text, and in which encoding, is decided as for a file that is opened.
#[test]
fn read_committed_version_when_the_system_has_a_code_page_should_decide_as_opening_the_file_does() {
    // Arrange
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), true);
    let repository = repository_with(&[("Old.txt", b"caf\xE9\n"), ("Zero.txt", b"caf\xE9\0\n")]).expect("git works");

    for name in ["Old.txt", "Zero.txt"] {
        let path = RepositoryPath::from_bytes(name.as_bytes().to_vec());

        // Act
        let version = repository.program().read_committed_version(&repository.folder(), "HEAD", &path, detection, MAXIMUM_CHANGE_MARK_BYTES);

        // Assert
        let opened = TextFile::read_as(&repository.path(name), detection).ok();
        let told = if let CommittedVersion::Text { file, .. } = &version { Some(file.clone()) } else { None };
        assert_eq!(told, opened, "case: {name}, {version:?}");
        assert!(opened.is_some() || matches!(version, CommittedVersion::NotText { .. }), "case: {name}, {version:?}");
    }
}

/// Covers GITLINK-027 and GITLINK-014: what is no text is told with its size and its date.
#[test]
fn read_committed_version_when_it_is_no_text_should_tell_its_size_and_date() {
    // Arrange
    let picture: &[u8] = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR";
    let repository = repository_with(&[("Picture.png", picture)]).expect("git works");

    // Act
    let version = version_in(&repository, "Picture.png");

    // Assert
    let CommittedVersion::NotText { size: told_size, date, .. } = version else { panic!("a picture is no text: {version:?}") };
    assert_eq!((told_size, date), (size(picture.len()), date_of_commit(&repository)));
}

/// Covers GITLINK-027: a version of exactly the limit is a text, and a larger one is told with the size that Git stores.
#[test]
fn read_committed_version_when_it_is_larger_than_the_limit_should_tell_its_size_only() {
    // Arrange
    let larger = MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1);
    let texts = [MAXIMUM_CHANGE_MARK_BYTES, larger].map(|length| "x".repeat(length));
    let repository = repository_with(&[("Largest.txt", texts[0].as_bytes()), ("Larger.txt", texts[1].as_bytes())]).expect("git works");

    // Act
    let [largest_read, larger_read] = ["Largest.txt", "Larger.txt"].map(|name| version_in(&repository, name));

    // Assert
    assert!(matches!(&largest_read, CommittedVersion::Text { file, .. } if file.text.len() == MAXIMUM_CHANGE_MARK_BYTES));
    assert_eq!(larger_read, CommittedVersion::TooLarge { size: Some(size(larger)), date: date_of_commit(&repository) });
}

/// Covers GITLINK-027: Git is not asked for a version that no encoding makes small enough. The filter would fail if it were.
#[test]
fn read_committed_version_when_it_is_very_large_should_not_ask_git_for_it() {
    // Arrange
    let length = MAXIMUM_CHANGE_MARK_BYTES.saturating_mul(3).saturating_add(1);
    let repository = repository_with(&[(".gitattributes", b"*.big filter=fails\n"), ("Huge.big", "x".repeat(length).as_bytes())]).expect("git works");
    repository.git(["config", "filter.fails.smudge", "exit 1"]).expect("git works");
    repository.git(["config", "filter.fails.required", "true"]).expect("git works");

    // Act
    let version = version_in(&repository, "Huge.big");

    // Assert
    assert_eq!(version, CommittedVersion::TooLarge { size: Some(size(length)), date: date_of_commit(&repository) });
}

/// Covers GITLINK-027 and COMPARE-061: line endings and encodings that Git stores in another form are those of the file on the disk.
#[test]
fn read_committed_version_when_git_stores_another_form_should_tell_what_a_checkout_writes() {
    // Arrange
    let attributes = b"*.crlf text eol=crlf\n*.wide text working-tree-encoding=UTF-16LE-BOM eol=lf\n";
    // In UTF-8 this is larger than the limit, and in UTF-16 smaller.
    let long = "\u{6F22}".repeat(MAXIMUM_CHANGE_MARK_BYTES.div_euclid(5).saturating_mul(2));
    let wide: Vec<u8> = "\u{FEFF}".encode_utf16().chain(long.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let files: [(&str, &[u8]); 3] = [(".gitattributes", attributes), ("Note.crlf", b"a\r\nb\r\n"), ("Long.wide", &wide)];
    let repository = repository_with(&files).expect("git works");
    let stored = repository.git(["cat-file", "-s", "HEAD:Long.wide"]).expect("git works").parse::<usize>().expect("git prints a size");
    assert!(stored > MAXIMUM_CHANGE_MARK_BYTES, "git stores UTF-8: {stored}");
    let date = date_of_commit(&repository);

    // Act
    let versions = ["Note.crlf", "Long.wide"].map(|name| version_in(&repository, name));

    // Assert
    let note = TextFile { text: "a\r\nb\r\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: Some(LineEnding::CarriageReturnLineFeed) };
    let [read_note, read_long] = versions;
    assert_eq!(read_note, CommittedVersion::Text { file: note, size: 6, date });
    let is_expected = matches!(&read_long, CommittedVersion::Text { file, size: told_size, .. }
        if file.encoding == TextEncoding::Utf16LittleEndian && file.text == long && *told_size == size(wide.len()));
    assert!(is_expected, "the long file is read as UTF-16");
}

/// Covers GITLINK-027: a filter that makes a version too large leaves its size unknown, one that may fail leaves what Git stores, and one that is required and
/// fails makes the version unreadable, with what Git says.
#[test]
fn read_committed_version_when_a_filter_changes_or_fails_should_tell_what_came_of_it() {
    // Arrange
    let attributes = b"*.grows filter=grows\n*.may filter=may\n*.must filter=must\n";
    let pointer = b"version 1\n";
    let files: [(&str, &[u8]); 4] = [(".gitattributes", attributes), ("a.grows", pointer), ("a.may", pointer), ("a.must", pointer)];
    let repository = repository_with(&files).expect("git works");
    let large = repository.root().join("large.txt");
    fs::write(&large, "x".repeat(MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1))).expect("the folder is writable");
    let grows = format!("cat \"{}\"", large.to_string_lossy().replace('\\', "/"));
    for (name, value) in [("grows.smudge", grows.as_str()), ("may.smudge", "exit 1"), ("must.smudge", "exit 1"), ("must.required", "true")] {
        repository.git(["config", &format!("filter.{name}"), value]).expect("git works");
    }
    let date = date_of_commit(&repository);

    // Act
    let [enlarged, optional, required] = ["a.grows", "a.may", "a.must"].map(|name| version_in(&repository, name));

    // Assert
    assert_eq!(enlarged, CommittedVersion::TooLarge { size: None, date });
    assert!(matches!(&optional, CommittedVersion::Text { file, .. } if file.text == "version 1\n"), "{optional:?}");
    assert!(matches!(&required, CommittedVersion::Unreadable { message } if message.as_str().contains("a.must")), "{required:?}");
}

/// Covers GITLINK-027: a path that the commit does not have, a folder, a file taken for a folder and a submodule are no files of it.
#[test]
fn read_committed_version_when_there_is_no_such_file_should_say_so() {
    // Arrange
    let repository = repository_with(&[("Folder/Note.txt", b"a\n")]).expect("git works");
    repository.add_to_index(&[("160000", 0, b"Module")]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "module"]).expect("git works");

    for name in ["Absent.txt", "Folder", "Folder/Absent.txt", "Folder/Note.txt/Note.txt", "Module"] {
        // Act
        let version = version_in(&repository, name);

        // Assert
        assert_eq!(version, CommittedVersion::NotThere, "case: {name}");
    }
}

/// Covers GITLINK-027: names with characters that mean something in a pattern or on a command line are taken literally.
#[test]
fn read_committed_version_when_the_name_is_unusual_should_take_it_literally() {
    // Arrange
    let repository = repository_with(&[("a.txt", b"other\n")]).expect("git works");
    let names = ["[ab].txt", "*.txt", "-n.txt", ":(top)a.txt", ":a.txt", "two\nlines.txt", "tab\tname.txt"];
    let entries = names.map(|name| ("100644", 0, name.as_bytes()));
    repository.add_to_index(&entries).expect("git works");
    repository.git(["commit", "--quiet", "--message", "names"]).expect("git works");

    // Act
    let found = names.map(|name| version_in(&repository, name));
    let not_there = ["[a].txt", "?.txt", ":(glob)*.txt"].map(|name| version_in(&repository, name));

    // Assert
    for (name, version) in names.iter().zip(found) {
        assert!(matches!(&version, CommittedVersion::Text { file, .. } if file.text == "text\n"), "case: {name:?}, {version:?}");
    }
    assert_eq!(not_there, [CommittedVersion::NotThere, CommittedVersion::NotThere, CommittedVersion::NotThere]);
}

/// Covers GITLINK-027 and GITLINK-030: where file names ignore letter case, another spelling names the file too.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn read_committed_version_when_the_letters_differ_in_case_should_find_the_file() {
    // Arrange
    let repository = repository_with(&[("Folder/Note.txt", b"a\n")]).expect("git works");

    // Act
    let version = version_in(&repository, "folder/NOTE.txt");

    // Assert
    assert!(matches!(&version, CommittedVersion::Text { file, .. } if file.text == "a\n"), "{version:?}");
}

/// Covers GITLINK-027 and COMPARE-063: when Git cannot read the version, the answer has a reason, and is not that there is no such file.
#[test]
fn read_committed_version_when_git_cannot_read_it_should_say_why() {
    // Arrange
    let repository = repository_with(&[("Note.txt", b"a\n"), ("Lost.txt", b"lost\n")]).expect("git works");
    let lost = repository.git(["rev-parse", "HEAD:Lost.txt"]).expect("git works");
    let (object_folder, object_name) = lost.split_at(2);
    let object: PathBuf = [".git", "objects", object_folder, object_name].iter().collect();
    let object = repository.folder().join(object);
    let mut permissions = fs::metadata(&object).expect("git stores the file by itself").permissions();
    #[expect(clippy::permissions_set_readonly_false, reason = "The file is deleted right after, which Windows refuses for a read-only one.")]
    permissions.set_readonly(false);
    fs::set_permissions(&object, permissions).expect("the file is this user's");
    fs::remove_file(&object).expect("the folder is writable");
    let not_a_program = repository.root().join("not-a-program");
    fs::write(&not_a_program, "not a program").expect("the folder is writable");
    let (git, missing, broken) = (repository.program(), GitProgram::new(repository.root().join("no-such-git")), GitProgram::new(not_a_program));
    let cases = [
        ("no Git", &missing, "HEAD", "Note.txt"),
        ("something that is no program", &broken, "HEAD", "Note.txt"),
        ("an unknown commit", &git, "0123456789012345678901234567890123456789", "Note.txt"),
        ("an option in place of a commit", &git, "--help", "Note.txt"),
        ("no commit", &git, "", "Note.txt"),
        ("a lost object", &git, "HEAD", "Lost.txt"),
    ];

    for (case, program, commit, name) in cases {
        let path = RepositoryPath::from_bytes(name.as_bytes().to_vec());

        // Act
        let version = program.read_committed_version(&repository.folder(), commit, &path, EncodingDetection::default(), MAXIMUM_CHANGE_MARK_BYTES);

        // Assert
        assert!(matches!(&version, CommittedVersion::Unreadable { message } if !message.as_str().is_empty()), "case: {case}, {version:?}");
    }
}

/// Covers GITLINK-027: whoever asks sets the limit, so that a comparison gets a text that is too large for the change marks.
#[test]
fn read_committed_version_when_the_limit_is_larger_should_tell_a_larger_text() {
    // Arrange
    let length = MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1);
    let repository = repository_with(&[("Larger.txt", "x".repeat(length).as_bytes())]).expect("git works");
    let path = RepositoryPath::from_bytes(b"Larger.txt".to_vec());

    // Act
    let version = repository.program().read_committed_version(&repository.folder(), "HEAD", &path, EncodingDetection::default(), length);

    // Assert
    assert!(matches!(&version, CommittedVersion::Text { file, .. } if file.text.len() == length));
}

/// Covers GITLINK-027 and COMPARE-062: a file is the same as a committed version when Git would store both under one id, under whichever name it is now.
#[test]
fn is_same_as_committed_when_asked_should_compare_what_git_stores() {
    // Arrange
    let picture: &[u8] = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR";
    let repository = repository_with(&[(".gitattributes", b"*.txt text\n"), ("Picture.png", picture), ("Lines.txt", b"a\nb\n")]).expect("git works");
    let folder = repository.folder();
    let files: [(&str, &[u8]); 4] =
        [("Same.png", picture), ("Other.png", b"\x89PNG\r\n\x1A\n\0\0\0\rIHDS"), ("Windows.txt", b"a\r\nb\r\n"), ("-Odd [name].png", picture)];
    for (name, bytes) in files {
        fs::write(folder.join(name), bytes).expect("the file can be written");
    }
    let cases = [
        ("the same bytes", "Picture.png", "Same.png", Some(true)),
        ("the file itself", "Picture.png", "Picture.png", Some(true)),
        ("an unusual name", "Picture.png", "-Odd [name].png", Some(true)),
        ("other bytes of the same length", "Picture.png", "Other.png", Some(false)),
        ("line endings that Git converts", "Lines.txt", "Windows.txt", Some(true)),
        ("no such file on the disk", "Picture.png", "Gone.png", None),
        ("no such file in the commit", "Gone.png", "Same.png", None),
    ];

    for (case, committed, name, expected) in cases {
        // Act
        let path = RepositoryPath::from_bytes(committed.as_bytes().to_vec());
        let is_same = repository.program().is_same_as_committed(&folder, "HEAD", &path, &folder.join(name));

        // Assert
        assert_eq!(is_same, expected, "case: {case}");
    }
    let path = RepositoryPath::from_bytes(b"Picture.png".to_vec());
    assert_eq!(repository.program().is_same_as_committed(&folder, "--help", &path, &folder.join("Same.png")), None, "an option is no commit");
}

/// Covers GITLINK-027 and COMPARE-062: two committed versions are the same when Git has both under one id, also those of a repository inside the repository.
#[test]
fn are_same_versions_when_asked_should_compare_the_ids() {
    // Arrange
    let picture: &[u8] = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR";
    let repository = repository_with(&[("Picture.png", picture), ("-Odd [name].png", picture), ("Other.png", b"\0other")]).expect("git works");
    repository.add_to_index(&[("160000", 0, b"Module")]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "module"]).expect("git works");
    let cases = [
        ("a renamed file", ("HEAD~1", "Picture.png"), ("HEAD", "-Odd [name].png"), Some(true)),
        ("other bytes", ("HEAD~1", "Picture.png"), ("HEAD", "Other.png"), Some(false)),
        ("a repository inside", ("HEAD", "Module"), ("HEAD", "Module"), Some(true)),
        ("a file and a repository inside", ("HEAD", "Picture.png"), ("HEAD", "Module"), Some(false)),
        ("no such file", ("HEAD", "Picture.png"), ("HEAD", "Gone.png"), None),
        ("an option in place of a commit", ("--help", "Picture.png"), ("HEAD", "Picture.png"), None),
        ("no commit", ("HEAD", "Picture.png"), ("", "Picture.png"), None),
    ];

    for (case, (one, one_name), (other, other_name), expected) in cases {
        let [one_path, other_path] = [one_name, other_name].map(|name| RepositoryPath::from_bytes(name.as_bytes().to_vec()));

        // Act
        let is_same = repository.program().are_same_versions(&repository.folder(), (one, &one_path), (other, &other_path));

        // Assert
        assert_eq!(is_same, expected, "case: {case}");
    }
}
