//! Integration tests for [`AnnotatedLines`], as the installed Git tells them (GITLINK-040, GITLINK-044).

use std::{fmt::Write as _, fs, iter, path::Path, time::UNIX_EPOCH};

use rustide_git::{AnnotatedLines, AnnotationRequest, RepositoryPath, RepositoryReader as _, StoredText, fixtures::TestRepository};
use rustide_text::EncodingDetection;

use crate::untrusted_repository::marker_path;

/// The most bytes that a text has in these tests.
const LIMIT: usize = 1024 * 1024;

/// Returns the path `name` in a repository.
fn path_of(name: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(name.as_bytes().to_vec())
}

/// Returns the text that Git has stored for the file `name` in the commit that is checked out.
fn stored(repository: &TestRepository, name: &str) -> Result<StoredText, String> {
    repository.program().read_stored_text(&repository.folder(), "HEAD", &path_of(name), EncodingDetection::default(), LIMIT)
}

/// Returns what Git tells of `request` in the repository at `folder`, in the order in which it comes.
fn annotated_in(repository: &TestRepository, folder: &Path, request: AnnotationRequest) -> Vec<Result<AnnotatedLines, String>> {
    let running = repository.program().start_annotation_read(folder, request);
    iter::from_fn(|| running.found.recv_blocking().ok()).collect()
}

/// Returns what Git tells of the whole file `name`, by its lines.
#[expect(clippy::expect_used, reason = "a file of which Git cannot tell must fail the test that asks for it")]
fn annotated(repository: &TestRepository, name: &str) -> Vec<AnnotatedLines> {
    let line_count = stored(repository, name).expect("the commit has a text").line_count();
    let request = AnnotationRequest { commit: "HEAD".to_owned(), path: path_of(name), line_count, first_lines: None };
    let told: Result<Vec<_>, _> = annotated_in(repository, &repository.folder(), request).into_iter().collect();
    let mut lines = told.expect("Git tells of every line");
    lines.sort_by_key(|annotated| annotated.lines.start);
    lines
}

/// Covers GITLINK-040: each line has the commit that changed it last, with its author, date and message, also the first commit of all.
#[test]
fn start_annotation_read_when_two_commits_changed_a_file_should_tell_the_commit_of_each_line() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "one\ntwo\nthree\n").expect("git works");
    let first = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.write("a.txt", "one\n2\nthree\n").expect("the folder is writable");
    let identity = ["-c", "user.name=Bea Beispiel", "-c", "user.email=bea@example.invalid"];
    let commit = ["commit", "--quiet", "--all", "--date", "2001-02-03T04:05:06Z", "--message", "Change two\n\nMore of it."];
    repository.git([identity.as_slice(), commit.as_slice()].concat()).expect("git works");
    let second = repository.git(["rev-parse", "HEAD"]).expect("git works");

    // Act
    let lines = annotated(&repository, "a.txt");

    // Assert
    let told: Vec<_> = lines.iter().map(|told| (told.lines.clone(), told.commit.id.as_str(), told.original_first_line)).collect();
    assert_eq!(told, [(0..1, first.as_str(), 0), (1..2, second.as_str(), 1), (2..3, first.as_str(), 2)]);
    let changed = &lines[1].commit;
    assert_eq!((changed.author.name.as_str(), changed.author.email.as_str(), changed.summary.as_str()), ("Bea Beispiel", "bea@example.invalid", "Change two"));
    let seconds = changed.author_date.and_then(|date| date.duration_since(UNIX_EPOCH).ok()).map(|since| since.as_secs());
    assert_eq!(seconds, Some(981_173_106));
    assert!(lines.iter().all(|line| !line.commit.is_history_cut_off), "the whole history is there");
}

/// Covers GITLINK-044: a file that was moved keeps the notes from before, with the path that it had then.
#[test]
fn start_annotation_read_when_the_file_was_moved_should_go_on_with_its_earlier_path() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("old \u{e9}/a.txt", "one\ntwo\nthree\nfour\n").expect("git works");
    let first = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.git(["mv", "old \u{e9}/a.txt", "b.txt"]).expect("git works");
    repository.commit_file("b.txt", "one\ntwo\nthree\nfour\nfive\n").expect("git works");

    // Act
    let lines = annotated(&repository, "b.txt");

    // Assert
    let told: Vec<_> = lines.iter().map(|told| (told.lines.clone(), told.commit.id == first, told.path.to_text())).collect();
    assert_eq!(told, [(0..4, true, "old \u{e9}/a.txt".to_owned()), (4..5, false, "b.txt".to_owned())]);
}

/// Covers GITLINK-044: the lines in view come before all others, and every line comes once.
#[test]
fn start_annotation_read_when_lines_are_wanted_first_should_tell_them_before_the_others() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let mut text = String::new();
    for number in 0..40 {
        writeln!(text, "line {number}").expect("a string takes everything");
        if number % 10 == 9 {
            repository.commit_file("a.txt", &text).expect("git works");
        }
    }
    let request = |first_lines| AnnotationRequest { commit: "HEAD".to_owned(), path: path_of("a.txt"), line_count: 40, first_lines };

    for (case, first) in [("in the middle", 12..18), ("at the beginning", 0..5), ("at the end and past it", 35..90), ("all", 0..40)] {
        // Act
        let told = annotated_in(&repository, &repository.folder(), request(Some(first.clone())));

        // Assert

        let wanted = first.start..first.end.min(40);
        let lines: Vec<usize> = told.into_iter().flat_map(|part| part.expect("Git tells of every line").lines).collect();
        let (mut came_first, mut all) = (lines[..wanted.len()].to_vec(), lines.clone());
        came_first.sort_unstable();
        all.sort_unstable();
        assert_eq!(came_first, wanted.collect::<Vec<_>>(), "case: {case}");
        assert_eq!(all, (0..40).collect::<Vec<_>>(), "case: {case}");
    }
}

/// Covers GITLINK-044: where the history on this computer begins, the lines can be older than the commit, which is told.
#[test]
fn start_annotation_read_when_the_history_is_shallow_should_say_where_it_is_cut_off() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "one\n").expect("git works");
    repository.commit_file("a.txt", "one\ntwo\n").expect("git works");
    repository.commit_file("a.txt", "one\ntwo\nthree\n").expect("git works");
    let address = format!("file://{}", repository.folder().display().to_string().replace('\\', "/"));
    let address = if cfg!(windows) { address.replace("file://", "file:///") } else { address };
    repository.git_in(repository.root(), ["clone", "--quiet", "--depth", "2", &address, "Shallow"], b"").expect("git works");
    let request = AnnotationRequest { commit: "HEAD".to_owned(), path: path_of("a.txt"), line_count: 3, first_lines: None };

    // Act
    let told = annotated_in(&repository, &repository.root().join("Shallow"), request);

    // Assert
    let mut cut_off: Vec<_> =
        told.into_iter().map(|lines| lines.expect("Git tells of every line")).map(|told| (told.lines, told.commit.is_history_cut_off)).collect();
    cut_off.sort_by_key(|(lines, _)| lines.start);
    assert_eq!(cut_off, [(0..2, true), (2..3, false)]);
}

/// Covers GITLINK-044: a commit that the user has told Git to look past, such as one that only formats, is looked past.
#[test]
fn start_annotation_read_when_git_is_told_to_look_past_a_commit_should_name_the_one_before() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "if(a) b();\n").expect("git works");
    let first = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.commit_file("a.txt", "if (a) b();\n").expect("git works");
    let formatted = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.write("formatting", &format!("{formatted}\n")).expect("the folder is writable");
    repository.git(["config", "blame.ignoreRevsFile", "formatting"]).expect("git works");

    // Act
    let lines = annotated(&repository, "a.txt");

    // Assert
    assert_eq!(lines.iter().map(|told| told.commit.id.as_str()).collect::<Vec<_>>(), [first.as_str()]);
}

/// Covers GITLINK-044: what Git cannot tell ends with a sentence, and a file without lines with nothing.
#[test]
fn start_annotation_read_when_there_is_nothing_to_tell_should_say_why() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let request = |commit: &str, name: &str, line_count| AnnotationRequest { commit: commit.to_owned(), path: path_of(name), line_count, first_lines: None };
    let without_commit = annotated_in(&repository, &repository.folder(), request("HEAD", "a.txt", 1));
    repository.commit_file("empty.txt", "").expect("git works");

    // Act
    let empty = annotated_in(&repository, &repository.folder(), request("HEAD", "empty.txt", 0));
    let missing = annotated_in(&repository, &repository.folder(), request("HEAD", "none.txt", 1));
    let option = annotated_in(&repository, &repository.folder(), request("--contents=/x", "empty.txt", 1));

    // Assert
    assert_eq!(empty, []);
    for (case, told) in [("no commit yet", without_commit), ("no such file", missing), ("an option", option)] {
        assert!(matches!(told.as_slice(), [Err(reason)] if reason.starts_with("Git cannot tell who changed the lines: ")), "case: {case}: {told:?}");
    }
}

/// Covers GITLINK-044: nobody waits for a read that is not wanted any more.
#[test]
fn start_annotation_read_when_it_is_dropped_should_end() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "one\n").expect("git works");
    let request = AnnotationRequest { commit: "HEAD".to_owned(), path: path_of("a.txt"), line_count: 1, first_lines: None };
    let running = repository.program().start_annotation_read(&repository.folder(), request);
    let found = running.found.clone();

    // Act
    drop(running.guard);

    // Assert
    let told: Vec<_> = iter::from_fn(|| found.recv_blocking().ok()).collect();
    assert!(found.is_closed(), "the read has ended, whatever it told before: {told:?}");
}

/// Covers GITLINK-044 and GITBASE-097: neither reading the text nor the notes starts a program that the repository names.
#[test]
fn start_annotation_read_when_the_repository_names_programs_should_start_none() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "one\ntwo\n").expect("git works");
    repository.commit_file("a.txt", "one\n2\n").expect("git works");
    repository.write(".gitattributes", "a.txt diff=custom\n*.any filter=custom\n").expect("the folder is writable");
    repository.write("b.any", "one\n").expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "attributes"]).expect("git works");
    let marking = format!("touch '{}'; cat", marker_path(&repository));
    for name in ["diff.custom.textconv", "diff.custom.command", "diff.external", "filter.custom.clean", "filter.custom.smudge", "core.pager", "core.fsmonitor"]
    {
        repository.git(["config", name, &marking]).expect("git works");
    }

    // Act
    let lines = annotated(&repository, "a.txt");
    let filtered = stored(&repository, "b.any");

    // Assert
    assert_eq!(lines.len(), 2);
    assert!(filtered.is_err(), "what Git stores is not what the file holds: {filtered:?}");
    assert!(!Path::new(&marker_path(&repository)).exists(), "a program of the repository was started");
}

/// Covers GITLINK-041 and GITLINK-044: the stored text comes as Git counts its lines, whatever a checkout makes of it.
#[test]
fn read_stored_text_when_the_file_has_other_line_breaks_or_an_encoding_should_have_the_lines_of_git() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write(".gitattributes", "crlf.txt text eol=crlf\nwide.txt text working-tree-encoding=UTF-16LE\n").expect("the folder is writable");
    let files: [(&str, &[u8]); 5] = [
        ("crlf.txt", b"a\r\nb\r\n"),
        ("wide.txt", b"a\0\n\0"),
        ("raw-wide.txt", b"\xFF\xFEa\0\n\0"),
        ("other-breaks.txt", b"\xFF\xFE\x0A\x01"),
        ("binary.txt", b"a\0\xFF\xFFb"),
    ];
    for (name, bytes) in files {
        fs::write(repository.path(name), bytes).expect("the folder is writable");
    }
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "files"]).expect("git works");

    // Act
    let texts = files.map(|(name, _)| stored(&repository, name).map(|found| found.text));
    let missing = stored(&repository, "none.txt");
    let too_large = repository.program().read_stored_text(&repository.folder(), "HEAD", &path_of("crlf.txt"), EncodingDetection::default(), 1);

    // Assert
    let [with_breaks, wide, raw_wide, other_breaks, binary] = texts;
    assert_eq!([with_breaks, wide, raw_wide], [Ok("a\nb\n".to_owned()), Ok("a\n".to_owned()), Ok("a\n".to_owned())]);
    for (case, result) in [("a letter with the byte of a line feed", other_breaks), ("no text", binary)] {
        assert!(result.is_err(), "case: {case}: {result:?}");
    }
    assert!(missing.is_err() && too_large.is_err(), "{missing:?}, {too_large:?}");
}
