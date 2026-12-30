//! Integration tests for [`GitProgram`](rustide_git::GitProgram) staging and unstaging lines of a file in a real repository (COMPARE-080 to COMPARE-086).

use std::{fs, io, ops::Range};

use rustide_git::{GitOperation, IndexPart, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_text::{EncodingDetection, LineIndex, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use crate::git_operations::{failure, run, run_with};

/// The file that the tests are about.
const FILE: &str = "Cart.cs";

/// How a text is written to a file.
type Encoder<'encoder> = &'encoder dyn Fn(&str) -> Vec<u8>;

/// An entry of the index: its mode, its stage and the path.
type Entry = (&'static str, u8, &'static [u8]);

/// The outcome of an operation that did what it should.
const DONE: Option<OperationOutcome> = Some(OperationOutcome::Succeeded { commit: None });

/// Returns the lines from `start` up to `end`, counted from 0.
fn lines(start: usize, end: usize) -> Range<LineIndex> {
    LineIndex::new(start)..LineIndex::new(end)
}

/// Returns the part of [`FILE`] that puts the lines `taken` of `source` in the place of the lines `replaced` of `seen`, and is the whole difference.
fn part((seen, replaced): (&str, Range<LineIndex>), (source, taken): (&str, Range<LineIndex>)) -> IndexPart {
    let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
    let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
    IndexPart {
        path: path.clone(),
        committed_path: path,
        seen: snapshot(seen),
        source: snapshot(source),
        replaced,
        around: taken.clone(),
        taken,
        white_space: WhiteSpaceAtEnds::Counted,
        detection: EncodingDetection::default(),
        further: Vec::new(),
    }
}

/// Returns the operation that stages `part`.
fn stage(part: IndexPart) -> GitOperation {
    GitOperation::StagePart { part: part.into() }
}

/// Returns the operation that unstages `part`.
fn unstage(part: IndexPart) -> GitOperation {
    GitOperation::UnstagePart { part: part.into() }
}

/// Returns a repository whose only commit has `bytes` as [`FILE`].
fn repository_with(bytes: &[u8]) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    fs::write(repository.path(FILE), bytes)?;
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--message", "start"])?;
    Ok(repository)
}

/// Returns the mode and the id of what is staged as [`FILE`], or an empty text when nothing is.
fn staged(repository: &TestRepository) -> String {
    let entry = repository.git(["ls-files", "--stage", "--", FILE]).unwrap_or_default();
    entry.split(" 0\t").next().unwrap_or_default().to_owned()
}

/// Returns what [`staged`] returns when the content is `bytes`.
fn ordinary(repository: &TestRepository, bytes: &[u8]) -> String {
    let id = repository.git_in(&repository.folder(), ["hash-object", "--stdin", "--no-filters"], bytes).unwrap_or_default();
    format!("100644 {id}")
}

/// Returns `text` in UTF-16 with a byte order mark.
fn in_utf_16(text: &str) -> Vec<u8> {
    [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

/// Covers COMPARE-083 and COMPARE-086: the staged version differs by the chosen line only and keeps line breaks, encoding, byte order mark and last line, and
/// the file on disk stays as it is.
#[test]
fn stage_part_when_a_line_is_staged_should_change_nothing_else_of_the_staged_version() {
    let in_windows_lines = |text: &str| text.replace('\n', "\r\n").into_bytes();
    let with_mark = |text: &str| [b"\xEF\xBB\xBF".as_slice(), text.as_bytes()].concat();
    let encoders: [(&str, Encoder<'_>); 4] =
        [("plain", &|text| text.as_bytes().to_vec()), ("CRLF", &in_windows_lines), ("byte order mark", &with_mark), ("UTF-16", &in_utf_16)];
    for (case, encode) in encoders {
        // Arrange
        let (committed, changed) = ("a\nb\nä", "a\nX\nY\nä");
        let repository = repository_with(&encode(committed)).expect("git works");
        fs::write(repository.path(FILE), encode(changed)).expect("the file can be written");

        // Act
        let outcome = run(&repository, stage(part((committed, lines(1, 2)), (changed, lines(1, 2)))));

        // Assert
        assert_eq!(outcome, DONE, "case: {case}");
        assert_eq!(staged(&repository), ordinary(&repository, &encode("a\nX\nä")), "case: {case}");
        assert_eq!(fs::read(repository.path(FILE)).ok(), Some(encode(changed)), "case: {case}");
    }
}

/// Covers COMPARE-086: Git stores the line breaks as it does when the whole file is staged.
#[test]
fn stage_part_when_git_converts_line_breaks_should_store_them_as_git_would() {
    // Arrange
    let repository = repository_with(b"a\nb\nend\n").expect("git works");
    repository.git(["config", "core.autocrlf", "true"]).expect("git works");
    let on_disk = "a\r\nX\r\nend\r\n";
    fs::write(repository.path(FILE), on_disk).expect("the file can be written");

    // Act
    let outcome = run(&repository, stage(part(("a\nb\nend\n", lines(1, 2)), (on_disk, lines(1, 2)))));

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(staged(&repository), ordinary(&repository, b"a\nX\nend\n"));
}

/// Covers COMPARE-080: some lines of a new file make it a staged file, and a deleted file is staged as deleted.
#[test]
fn stage_part_when_one_side_has_no_file_should_add_or_remove_it() {
    // Arrange
    let added = repository_with(b"").expect("git works");
    added.git(["rm", "--quiet", "--cached", FILE]).expect("git works");
    added.git(["commit", "--quiet", "--message", "without it"]).expect("git works");
    fs::write(added.path(FILE), "a\nb\n").expect("the file can be written");
    let deleted = repository_with(b"a\nb\n").expect("git works");
    fs::remove_file(deleted.path(FILE)).expect("the file is there");

    // Act
    let added_outcome = run(&added, stage(part(("", lines(0, 0)), ("a\nb\n", lines(0, 1)))));
    let deleted_outcome = run(&deleted, stage(part(("a\nb\n", lines(0, 3)), ("", lines(0, 1)))));

    // Assert
    assert_eq!((added_outcome, deleted_outcome), (DONE, DONE));
    assert_eq!(staged(&added), ordinary(&added, b"a\n"));
    assert_eq!(staged(&deleted), "");
}

/// Covers COMPARE-081: the lines of the last commit come back, a new file goes out of the index with its last line, and a staged deletion is taken back. The
/// file on disk stays as it is.
#[test]
fn unstage_part_when_lines_are_unstaged_should_leave_the_file_on_disk() {
    // Arrange
    let changed = repository_with(b"a\nb\nend\n").expect("git works");
    fs::write(changed.path(FILE), "a\nX\nY\nend\n").expect("the file can be written");
    changed.git(["add", "--all"]).expect("git works");
    fs::write(changed.path(FILE), "changed again\n").expect("the file can be written");
    let added = TestRepository::new().expect("git works");
    fs::write(added.path(FILE), "a\n").expect("the file can be written");
    added.git(["add", "--all"]).expect("git works");
    let deleted = repository_with(b"a\nb\n").expect("git works");
    deleted.git(["rm", "--quiet", FILE]).expect("git works");

    // Act
    let changed_outcome = run(&changed, unstage(part(("a\nX\nY\nend\n", lines(2, 3)), ("a\nb\nend\n", lines(2, 2)))));
    let added_outcome = run(&added, unstage(part(("a\n", lines(0, 2)), ("", lines(0, 1)))));
    let deleted_outcome = run(&deleted, unstage(part(("", lines(0, 1)), ("a\nb\n", lines(0, 3)))));

    // Assert
    assert_eq!((changed_outcome, added_outcome, deleted_outcome), (DONE, DONE, DONE));
    assert_eq!(staged(&changed), ordinary(&changed, b"a\nX\nend\n"));
    assert_eq!(fs::read(changed.path(FILE)).ok().as_deref(), Some(b"changed again\n".as_slice()));
    assert_eq!(staged(&added), "");
    assert!(added.path(FILE).exists(), "the new file stays on the disk");
    assert_eq!(staged(&deleted), ordinary(&deleted, b"a\nb\n"));
}

/// Covers COMPARE-086: when the file or the staged version is another one than was compared, nothing is written and the message says so.
#[test]
fn stage_part_when_a_version_has_changed_should_write_nothing_and_say_so() {
    let (committed, changed) = ("a\nb\nend\n", "a\nX\nend\n");
    for (case, on_disk, in_index, said) in [
        ("the file", "a\nother\nend\n", committed, "has changed"),
        ("the staged version", changed, "a\nother\nend\n", "has changed"),
        ("staged already", changed, changed, "already"),
        ("no text", "a\0b\n", committed, "Nothing was staged"),
    ] {
        // Arrange
        let repository = repository_with(committed.as_bytes()).expect("git works");
        fs::write(repository.path(FILE), in_index).expect("the file can be written");
        repository.git(["add", "--all"]).expect("git works");
        fs::write(repository.path(FILE), on_disk).expect("the file can be written");
        let before = staged(&repository);

        // Act
        let outcome = run(&repository, stage(part((committed, lines(1, 2)), (changed, lines(1, 2)))));

        // Assert
        let message = failure(outcome).map_or_else(String::new, |(_, message)| message.as_str().to_owned());
        assert!(message.contains(said) && message.contains(FILE), "case: {case}, {message}");
        assert_eq!(staged(&repository), before, "case: {case}");
    }
}

/// Covers COMPARE-086: a file in conflict, one that is not in the index any more, and what is no ordinary file are refused, and the index stays as it is.
#[test]
fn stage_part_when_the_index_has_no_ordinary_file_should_refuse() {
    let cases: [(&str, &[Entry], &str); 3] = [
        ("in conflict", &[("100644", 1, b"Cart.cs"), ("100644", 2, b"Cart.cs"), ("100644", 3, b"Cart.cs")], "conflict"),
        ("not there", &[], "not in Git's index"),
        ("a link", &[("120000", 0, b"Cart.cs")], "no ordinary file"),
    ];
    for (case, entries, said) in cases {
        // Arrange
        let repository = repository_with(b"text\n").expect("git works");
        repository.git(["rm", "--quiet", "--cached", FILE]).expect("git works");
        repository.add_to_index(entries).expect("git works");
        fs::write(repository.path(FILE), "other\n").expect("the file can be written");
        let index = || repository.git(["ls-files", "--stage"]).unwrap_or_default();
        let before = index();

        // Act
        let outcome = run(&repository, stage(part(("text\n", lines(0, 1)), ("other\n", lines(0, 1)))));

        // Assert
        let message = failure(outcome).map_or_else(String::new, |(_, message)| message.as_str().to_owned());
        assert!(message.contains(said), "case: {case}, {message}");
        assert_eq!(index(), before, "case: {case}");
    }
}

/// Covers COMPARE-080: a file that can be run stays one.
#[test]
fn stage_part_when_the_file_can_be_run_should_keep_its_mode() {
    // Arrange
    let repository = repository_with(b"a\nb\n").expect("git works");
    repository.git(["update-index", "--chmod=+x", FILE]).expect("git works");
    fs::write(repository.path(FILE), "a\nX\n").expect("the file can be written");

    // Act
    let outcome = run(&repository, stage(part(("a\nb\n", lines(1, 2)), ("a\nX\n", lines(1, 2)))));

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(staged(&repository), ordinary(&repository, b"a\nX\n").replace("100644", "100755"));
}

/// Covers COMPARE-083 and COMPARE-086: whoever takes line after line, in whatever order, is never refused and never gets another order of the lines, although
/// two of them are equal and the comparison goes on showing the texts from before.
#[test]
fn stage_part_when_equal_lines_are_taken_one_by_one_should_keep_their_order() {
    let (without, with) = ("a\nend\n", "a\n}\n\n}\n\nend\n");
    let orders: [[usize; 4]; 5] = [[1, 2, 3, 4], [4, 3, 2, 1], [3, 2, 1, 4], [2, 4, 3, 1], [3, 1, 4, 2]];
    for (order, is_staged) in orders.into_iter().flat_map(|order| [(order, true), (order, false)]) {
        // Arrange
        let (committed, changed) = if is_staged { (without, with) } else { (with, without) };
        let repository = repository_with(committed.as_bytes()).expect("git works");
        fs::write(repository.path(FILE), changed).expect("the file can be written");
        if !is_staged {
            repository.git(["add", "--all"]).expect("git works");
        }
        let program = repository.program();
        let mut taken = vec![0, 5, 6];

        for line in order {
            // Act
            let row = part((without, lines(1, 1)), (with, lines(line, line + 1)));
            let row = IndexPart { around: lines(1, 5), ..row };
            let outcome = run_with(&program, &repository, if is_staged { stage(row) } else { unstage(row) });

            // Assert
            taken.push(line);
            taken.sort_unstable();
            let expected = taken.iter().filter_map(|known| with.split('\n').nth(*known)).collect::<Vec<_>>().join("\n");
            assert_eq!(outcome, DONE, "line {line} of {order:?}, staged: {is_staged}");
            assert_eq!(staged(&repository), ordinary(&repository, expected.as_bytes()), "line {line} of {order:?}, staged: {is_staged}");
        }
    }
}
/// Covers COMPARE-086: nothing but the chosen lines differs from before. A line of a new file in a folder is not staged while the index has a file where that
/// folder is, because Git would take that one out for it.
#[test]
fn stage_part_when_the_index_has_a_file_where_the_folder_is_should_refuse() {
    // Arrange
    let repository = repository_with(b"a\nb\n").expect("git works");
    fs::remove_file(repository.path(FILE)).expect("the file is there");
    repository.write("Cart.cs/Parts/Line.cs", "a\nb\n").expect("the file can be written");
    let index = || repository.git(["ls-files", "--stage"]).unwrap_or_default();
    let before = index();
    let path = RepositoryPath::from_bytes(b"Cart.cs/Parts/Line.cs".to_vec());
    let line = part(("", lines(0, 0)), ("a\nb\n", lines(0, 1)));

    // Act
    let outcome = run(&repository, stage(IndexPart { path: path.clone(), committed_path: path, ..line }));

    // Assert
    let message = failure(outcome).map_or_else(String::new, |(_, message)| message.as_str().to_owned());
    assert!(message.contains("has a file with the name Cart.cs"), "{message}");
    assert_eq!(index(), before);
}

/// Covers COMPARE-080 and COMPARE-086: of two files whose names differ only in letter case, the one that is named is staged and the other stays as it is. When
/// neither is, nothing is staged where the names mean the same, and nowhere a third one is added.
#[test]
fn stage_part_when_two_files_differ_only_in_letter_case_should_change_only_the_named_one() {
    for (named, is_done) in [("cart.cs", true), ("CART.cs", false)] {
        // Arrange
        let repository = repository_with(b"a\nb\n").expect("git works");
        repository.git(["config", "core.ignoreCase", "false"]).expect("git works");
        repository.add_to_index(&[("100644", 0, b"cart.cs")]).expect("git works");
        let entry = |name: &str| repository.git(["ls-files", "--stage", "--", name]).unwrap_or_default();
        let (other, before, changed) = (entry("Cart.cs"), "text\n", "X\ntext\n");
        fs::write(repository.path(named), changed).expect("the file can be written");
        let path = RepositoryPath::from_bytes(named.as_bytes().to_vec());
        let row = part((before, lines(0, 0)), (changed, lines(0, 1)));

        // Act
        let outcome = run(&repository, stage(IndexPart { path: path.clone(), committed_path: path, ..row }));

        // Assert
        let staged = repository.git(["show", ":cart.cs"]).expect("git works");
        let count = repository.git(["ls-files"]).unwrap_or_default().lines().count();
        assert_eq!((outcome == DONE, count), (is_done, 2), "{named}: {outcome:?}");
        assert_eq!(staged.starts_with("X\n"), is_done, "{named}: {staged}");
        assert_eq!(entry("Cart.cs"), other, "{named}");
    }
}

/// Covers COMPARE-081: a staged deletion is taken back under the name that the last commit has, also when the project spells it in other letter cases.
#[cfg(windows)]
#[test]
fn unstage_part_when_a_deleted_file_is_named_in_other_letter_cases_should_bring_it_back() {
    // Arrange
    let repository = repository_with(b"a\nb\n").expect("git works");
    repository.git(["rm", "--quiet", FILE]).expect("git works");
    let path = RepositoryPath::from_bytes(b"cart.cs".to_vec());
    let all = part(("", lines(0, 1)), ("a\nb\n", lines(0, 3)));

    // Act
    let outcome = run(&repository, unstage(IndexPart { path: path.clone(), committed_path: path, ..all }));

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(repository.git(["ls-files"]).unwrap_or_default().trim(), FILE);
}
