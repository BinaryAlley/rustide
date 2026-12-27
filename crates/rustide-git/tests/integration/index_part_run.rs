//! Integration tests for [`IndexPart`]: taking every difference of a file one after the other, in any order, gives the bytes that Git gives for the whole file,
//! whatever line breaks and settings for them there are (COMPARE-080 to COMPARE-082, COMPARE-086).

use std::{fs, io, ops::Range, process::Command, sync::atomic::AtomicBool};

use rustide_git::{GitOperation, IndexPart, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_testkit::DeterministicRandom;
use rustide_text::{
    ChosenLines, ComparedSide, EncodingDetection, LineIndex, TextBuffer, TextComparison, TextEncoding, TextSnapshot, TextVersion, WhiteSpaceAtEnds,
    edits_with_lines_of,
};
use rustide_workspace::TextFile;

use crate::git_operations::{failure, run};

/// The file that the tests are about.
const FILE: &str = "Cart.cs";

/// The outcome of an operation that did what it should.
const DONE: Option<OperationOutcome> = Some(OperationOutcome::Succeeded { commit: None });

/// The values of `core.autocrlf`.
const CONVERSIONS: [&str; 3] = ["true", "input", "false"];

/// What `.gitattributes` says of the file.
const ATTRIBUTES: [&str; 5] = ["", "text", "eol=crlf", "eol=lf", "-text"];

/// How many files there are for each setting.
const FILES_PER_SETTING: usize = 3;

/// The most differences that a file of these tests can have.
const MOST_DIFFERENCES: usize = 32;

/// The signature of UTF-8.
const MARK: &str = "\u{feff}";

/// A repository with a file whose committed version and version on the disk are random.
struct RandomFile {
    /// The repository.
    repository: TestRepository,
    /// What the file is, for messages.
    case: String,
}

impl RandomFile {
    /// Creates one with `conversion` for `core.autocrlf` and with `attribute`.
    fn new(conversion: &str, attribute: &str, random: &mut DeterministicRandom) -> io::Result<Self> {
        let (committed, on_disk) = random_versions(random);
        let repository = TestRepository::new()?;
        repository.git(["config", "core.autocrlf", conversion])?;
        repository.write(".gitattributes", &format!("{FILE} {attribute}\n"))?;
        repository.git(["add", ".gitattributes"])?;
        // As it is, also when Git would have stored it in another way.
        let object = repository.git_in(&repository.folder(), ["hash-object", "-w", "--stdin"], committed.as_bytes())?;
        repository.git(["update-index", "--add", "--cacheinfo", &format!("100644,{object},{FILE}")])?;
        repository.git(["commit", "--quiet", "--message", "start"])?;
        fs::write(repository.path(FILE), &on_disk)?;
        Ok(Self { repository, case: format!("autocrlf {conversion}, attribute {attribute:?}, {committed:?} and {on_disk:?}") })
    }

    /// Returns the version that `name` names, such as `HEAD:Cart.cs`, as a checkout writes it and a comparison shows it, with its encoding.
    fn version(&self, name: &str) -> (TextSnapshot, TextEncoding) {
        let decoded = TextEncoding::decode(&self.output_of(&["cat-file", "--filters", name])).expect("the version is a text");
        (snapshot(&decoded.text), decoded.encoding)
    }

    /// Returns the version of the last commit as [`Self::version`] does.
    fn committed(&self) -> (TextSnapshot, TextEncoding) {
        self.version(&format!("HEAD:{FILE}"))
    }

    /// Returns the bytes that Git prints with `arguments`.
    fn output_of(&self, arguments: &[&str]) -> Vec<u8> {
        let mut command = Command::new("git");
        self.repository.prepare(command.args(arguments).current_dir(self.repository.folder()));
        command.output().expect("git works").stdout
    }

    /// Returns the text of the file on the disk.
    fn on_disk(&self) -> TextSnapshot {
        snapshot(&TextFile::read(&self.repository.path(FILE)).expect("the file is a text").text)
    }

    /// Returns the id of the staged version.
    fn staged_id(&self) -> String {
        self.repository.git(["rev-parse", &format!(":{FILE}")]).expect("the file is staged")
    }

    /// Returns the id that the staged version would have if Git staged the whole file now, and leaves everything as it is.
    fn id_after_adding(&self) -> String {
        let (index, kept) = (self.repository.path(".git").join("index"), self.repository.root().join("kept-index"));
        fs::copy(&index, &kept).expect("the index can be copied");
        self.repository.git(["add", "--", FILE]).expect("git works");
        let id = self.staged_id();
        fs::copy(&kept, &index).expect("the index can be brought back");
        id
    }

    /// Returns the lines of what Git stores under `id`.
    fn stored_lines(&self, id: &str) -> Vec<String> {
        lines_of(&snapshot(&TextEncoding::decode(&self.output_of(&["cat-file", "blob", id])).expect("the content is a text").text))
    }
}

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Returns the lines of `text` without their line breaks.
fn lines_of(text: &TextSnapshot) -> Vec<String> {
    (0..text.line_count()).map_while(|line| text.line_text(LineIndex::new(line))).map(String::from).collect()
}

/// Returns two versions of a file that have most lines in common, with line breaks of every kind, with and without one at the end and a byte order mark.
fn random_versions(random: &mut DeterministicRandom) -> (String, String) {
    let kinds: &[&str] = [&["\n"][..], &["\r\n"], &["\n", "\r\n"], &["\n", "\r\n", "\r"]][random.usize_in(0..=3)];
    let line_break = |random: &mut DeterministicRandom| kinds[random.usize_in(0..=kinds.len() - 1)];
    let mut versions = [String::new(), String::new()];
    for version in &mut versions {
        if random.usize_in(0..=3) == 0 {
            version.push_str(MARK);
        }
    }
    let [committed, on_disk] = &mut versions;
    for line in 0..random.usize_in(1..=9) {
        let content = ["", "a", "b", "\u{e9}"][random.usize_in(0..=3)];
        let (own, other) = (line_break(random), line_break(random));
        let change = random.usize_in(0..=9);
        if change != 0 {
            committed.push_str(content);
            committed.push_str(own);
        }
        match change {
            1 => {}
            2 | 3 => on_disk.push_str(&format!("changed {line}{other}")),
            4 => on_disk.push_str(&format!("{content}{other}")),
            _ => on_disk.push_str(&format!("{content}{own}")),
        }
    }
    for version in &mut versions {
        if random.usize_in(0..=2) == 0 {
            version.push_str("end");
        }
    }
    versions.into()
}

/// Returns the parts, each a whole difference, that make the text on `into` into the other one, in random order.
fn parts_of(left: &TextSnapshot, right: &TextSnapshot, into: ComparedSide, random: &mut DeterministicRandom) -> Vec<IndexPart> {
    let comparison = TextComparison::try_new(left, right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
    let mut parts = Vec::new();
    for index in 0..comparison.difference_count() {
        let whole = comparison.difference(index).expect("the difference is there");
        let (replaced, taken): (Range<LineIndex>, Range<LineIndex>) = match into {
            ComparedSide::Left => (whole.left_lines, whole.right_lines),
            ComparedSide::Right => (whole.right_lines, whole.left_lines),
        };
        let part = IndexPart {
            path: path.clone(),
            committed_path: path.clone(),
            seen: comparison.text(into).clone(),
            source: comparison.text(into.other()).clone(),
            replaced,
            around: taken.clone(),
            taken,
            detection: EncodingDetection::default(),
        };
        parts.insert(random.usize_in(0..=parts.len()), part);
    }
    parts
}

/// Calls `check` with files for every attribute with `conversion` for `core.autocrlf`, and returns for how many it says that all parts were taken.
fn count_checked(conversion: &str, mut check: impl FnMut(&RandomFile, &mut DeterministicRandom) -> bool) -> usize {
    let mut random = DeterministicRandom::default();
    let mut count = 0;
    for attribute in ATTRIBUTES {
        for _ in 0..FILES_PER_SETTING {
            let file = RandomFile::new(conversion, attribute, &mut random).expect("git works");
            count += usize::from(check(&file, &mut random));
        }
    }
    count
}

/// Stages the parts of `file` one after the other. Returns whether all were staged, and not refused because Git stores other lines than the file has.
fn stage_all(file: &RandomFile, random: &mut DeterministicRandom) -> bool {
    let (seen, _) = file.committed();
    let on_disk = file.on_disk();
    let mut parts = parts_of(&seen, &on_disk, ComparedSide::Left, random);
    let part_count = parts.len();
    while let Some(part) = parts.pop() {
        let (before, whole) = (file.staged_id(), file.id_after_adding());
        let outcome = run(&file.repository, GitOperation::StagePart { part: part.into() });
        if let Some((_, message)) = failure(outcome.clone()) {
            let are_same = [(&before, &seen), (&whole, &on_disk)].map(|(id, shown)| file.stored_lines(id) == lines_of(shown));
            assert!(are_same != [true, true], "refused for no reason: {}, {}", message.as_str(), file.case);
            assert_eq!(file.staged_id(), before, "{}", file.case);
            return false;
        }
        assert_eq!(outcome, DONE, "{}", file.case);
        if parts.is_empty() {
            assert_eq!(file.staged_id(), whole, "{}", file.case);
        }
    }
    part_count > 0
}

/// Unstages the parts of `file`, all of which is staged, one after the other. Returns whether all were unstaged, and not refused because Git stores other lines
/// than a checkout has.
fn unstage_all(file: &RandomFile, random: &mut DeterministicRandom) -> bool {
    file.repository.git(["add", "--", FILE]).expect("git works");
    let committed = file.repository.git(["rev-parse", &format!("HEAD:{FILE}")]).expect("git works");
    let ((left, _), (right, _)) = (file.committed(), file.version(&format!(":{FILE}")));
    let mut parts = parts_of(&left, &right, ComparedSide::Right, random);
    let part_count = parts.len();
    while let Some(part) = parts.pop() {
        let before = file.staged_id();
        let outcome = run(&file.repository, GitOperation::UnstagePart { part: part.into() });
        if let Some((_, message)) = failure(outcome.clone()) {
            let are_same = [(&before, &right), (&committed, &left)].map(|(id, shown)| file.stored_lines(id) == lines_of(shown));
            assert!(are_same != [true, true], "refused for no reason: {}, {}", message.as_str(), file.case);
            assert_eq!(file.staged_id(), before, "{}", file.case);
            return false;
        }
        assert_eq!(outcome, DONE, "{}", file.case);
    }
    assert!(part_count == 0 || file.staged_id() == committed, "{}", file.case);
    part_count > 0
}

/// Undoes the differences of `file` one after the other in its text. Returns whether there were some.
fn undo_all(file: &RandomFile, random: &mut DeterministicRandom) -> bool {
    let (left, encoding) = file.committed();
    let mut document = TextBuffer::from_snapshot(file.on_disk());
    let mut undone_count = 0;
    for _ in 0..MOST_DIFFERENCES {
        let right = document.snapshot();
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
        let Some(last) = comparison.difference_count().checked_sub(1) else { break };
        let part = comparison.part_of_difference(random.usize_in(0..=last), &ChosenLines::All).expect("the difference is there");
        document.apply(&edits_with_lines_of(&right, part.right_lines, &left, part.left_lines)).expect("the edits are in the text");
        undone_count += 1;
    }
    if undone_count == 0 {
        return false;
    }
    fs::remove_file(file.repository.path(FILE)).expect("the file is there");
    file.repository.git(["checkout", "HEAD", "--", FILE]).expect("git works");
    let written = encoding.try_encode(&document.snapshot().to_text()).ok();
    assert_eq!(written, fs::read(file.repository.path(FILE)).ok(), "{}", file.case);
    true
}

/// Covers COMPARE-080 and COMPARE-086: the last part that is staged makes the staged version what `git add` makes it.
#[test]
fn stage_part_when_every_part_is_staged_in_any_order_should_give_what_git_stages() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, stage_all);

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were staged with {conversion}");
    }
}

/// Covers COMPARE-081 and COMPARE-086: the last part that is unstaged makes the staged version that of the last commit.
#[test]
fn unstage_part_when_every_part_is_unstaged_in_any_order_should_give_the_committed_version() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, unstage_all);

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were unstaged with {conversion}");
    }
}

/// Covers COMPARE-082 and COMPARE-086: the last difference that is undone makes the text the version at the left as a checkout writes it.
#[test]
fn edits_with_lines_of_when_every_difference_is_undone_in_any_order_should_give_what_a_checkout_writes() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, undo_all);

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were undone with {conversion}");
    }
}

/// Covers COMPARE-086: a line with a character outside of ASCII comes into a staged version without one in the encoding of the file, also while other
/// differences are left, and what would be read as another text there is refused.
#[test]
fn stage_part_when_the_encodings_differ_should_write_right_bytes_or_refuse() {
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), true);
    let cases: [(&str, &[u8], &[u8], Option<&[u8]>); 4] = [
        ("plain staged version", b"one\ntwo\nend\n", b"one\ncaf\xE9\nEND\n", Some(b"one\ncaf\xE9\nend\n")),
        ("staged version in UTF-8", b"one\ntwo\nend \xC3\xA9\n", b"one\ncaf\xE9\nEND\n", Some(b"one\ncaf\xC3\xA9\nend \xC3\xA9\n")),
        ("no such character in the code page", b"one\ntwo\nend \xE9\n", b"one\n\xE4\xBD\xA0\nEND\n", None),
        ("bytes that would be read as UTF-8", b"\xE9\ntwo\n\xC3\n", b"one\n\xC3\x83\xC2\xA9\nEND\n", Some(b"\xE9\n\xC3\xA9\n\xC3\n")),
    ];
    for (case, committed, on_disk, expected) in cases {
        // Arrange
        let repository = TestRepository::new().expect("git works");
        fs::write(repository.path(FILE), committed).expect("the file can be written");
        repository.git(["add", "--all"]).expect("git works");
        repository.git(["commit", "--quiet", "--message", "start"]).expect("git works");
        fs::write(repository.path(FILE), on_disk).expect("the file can be written");
        let text = |bytes: &[u8]| snapshot(&detection.decode(bytes).expect("the bytes are a text").text);
        let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
        let line = LineIndex::new(1)..LineIndex::new(2);
        let (seen, source) = (text(committed), text(on_disk));
        let part = IndexPart { path: path.clone(), committed_path: path, seen, source, replaced: line.clone(), taken: line.clone(), around: line, detection };
        let id_of = |bytes: &[u8]| repository.git_in(&repository.folder(), ["hash-object", "--stdin", "--no-filters"], bytes).ok();

        // Act
        let outcome = run(&repository, GitOperation::StagePart { part: part.into() });

        // Assert
        let staged = repository.git(["rev-parse", &format!(":{FILE}")]).ok();
        assert_eq!(staged, id_of(expected.unwrap_or(committed)), "case: {case}, {outcome:?}");
        assert_eq!(outcome == DONE, expected.is_some(), "case: {case}, {outcome:?}");
    }
}
