//! Integration tests for [`IndexPart`]: taking every difference of a file one after the other, in any order, gives the bytes that Git gives for the whole file,
//! whatever line breaks and settings for them there are (COMPARE-080 to COMPARE-082, COMPARE-086).

use std::{error::Error, fs, ops::Range, process::Command, sync::atomic::AtomicBool};

use rustide_git::{GitOperation, IndexPart, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_testkit::DeterministicRandom;
use rustide_text::{
    ChosenLines, ComparedSide, EncodingDetection, LineIndex, TextBuffer, TextComparison, TextEncoding, TextSnapshot, TextVersion, WhiteSpaceAtEnds,
    edits_with_lines_of,
};
use rustide_workspace::TextFile;

use crate::git_operations::{failure, run};

/// What a helper of these tests returns, or why it could not.
type Checked<Value> = Result<Value, Box<dyn Error>>;

/// The bytes of a file: those of the last commit, those on the disk, and those that are staged afterwards, if anything is.
type EncodingCase = (&'static str, &'static [u8], &'static [u8], Option<&'static [u8]>);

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
    fn new(conversion: &str, attribute: &str, random: &mut DeterministicRandom) -> Checked<Self> {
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

    /// Returns that `problem` was found with this file, unless `is_right`.
    fn check(&self, is_right: bool, problem: &str) -> Checked<()> {
        if is_right { Ok(()) } else { Err(format!("{problem}: {}", self.case).into()) }
    }

    /// Returns the version that `name` names, such as `HEAD:Cart.cs`, as a checkout writes it and a comparison shows it, with its encoding.
    fn version(&self, name: &str) -> Checked<(TextSnapshot, TextEncoding)> {
        let decoded = TextEncoding::decode(&self.output_of(&["cat-file", "--filters", name])?)?;
        Ok((snapshot(&decoded.text), decoded.encoding))
    }

    /// Returns the version of the last commit as [`Self::version`] does.
    fn committed(&self) -> Checked<(TextSnapshot, TextEncoding)> {
        self.version(&format!("HEAD:{FILE}"))
    }

    /// Returns the bytes that Git prints with `arguments`.
    fn output_of(&self, arguments: &[&str]) -> Checked<Vec<u8>> {
        let mut command = Command::new("git");
        self.repository.prepare(command.args(arguments).current_dir(self.repository.folder()));
        Ok(command.output()?.stdout)
    }

    /// Returns the text of the file on the disk.
    fn on_disk(&self) -> Checked<TextSnapshot> {
        Ok(snapshot(&TextFile::read(&self.repository.path(FILE))?.text))
    }

    /// Returns the id of the staged version.
    fn staged_id(&self) -> Checked<String> {
        Ok(self.repository.git(["rev-parse", &format!(":{FILE}")])?)
    }

    /// Returns the id that the staged version would have if Git staged the whole file now, and leaves everything as it is.
    fn id_after_adding(&self) -> Checked<String> {
        let (index, kept) = (self.repository.path(".git").join("index"), self.repository.root().join("kept-index"));
        fs::copy(&index, &kept)?;
        self.repository.git(["add", "--", FILE])?;
        let id = self.staged_id()?;
        fs::copy(&kept, &index)?;
        Ok(id)
    }

    /// Returns the lines of what Git stores under `id`.
    fn stored_lines(&self, id: &str) -> Checked<Vec<String>> {
        Ok(lines_of(&snapshot(&TextEncoding::decode(&self.output_of(&["cat-file", "blob", id])?)?.text)))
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

/// Returns one of `choices`, or nothing of its kind when there are none.
fn one_of<Choice: Copy + Default>(choices: &[Choice], random: &mut DeterministicRandom) -> Choice {
    let last = choices.len().saturating_sub(1);
    choices.get(random.usize_in(0..=last)).copied().unwrap_or_default()
}

/// Returns two versions of a file that have most lines in common, with line breaks of every kind, with and without one at the end and a byte order mark.
fn random_versions(random: &mut DeterministicRandom) -> (String, String) {
    let kinds = one_of(&[&["\n"][..], &["\r\n"], &["\n", "\r\n"], &["\n", "\r\n", "\r"]], random);
    let mut versions = [String::new(), String::new()];
    for version in &mut versions {
        if random.usize_in(0..=3) == 0 {
            version.push_str(MARK);
        }
    }
    let [committed, on_disk] = &mut versions;
    for line in 0..random.usize_in(1..=9) {
        let content = one_of(&["", "a", "b", "\u{e9}"], random);
        let (own, other) = (one_of(kinds, random), one_of(kinds, random));
        let change = random.usize_in(0..=9);
        if change != 0 {
            committed.push_str(content);
            committed.push_str(own);
        }
        match change {
            1 => {}
            2 | 3 => on_disk.extend(["changed ", &line.to_string(), other]),
            4 => on_disk.extend([content, other]),
            _ => on_disk.extend([content, own]),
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
fn parts_of(left: &TextSnapshot, right: &TextSnapshot, into: ComparedSide, random: &mut DeterministicRandom) -> Checked<Vec<IndexPart>> {
    let comparison = TextComparison::try_new(left, right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).ok_or("nobody stops the comparison")?;
    let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
    let mut parts = Vec::new();
    for index in 0..comparison.difference_count() {
        let whole = comparison.difference(index).ok_or("the difference is there")?;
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
            white_space: comparison.white_space(),
            detection: EncodingDetection::default(),
            further: Vec::new(),
        };
        parts.insert(random.usize_in(0..=parts.len()), part);
    }
    Ok(parts)
}

/// Calls `check` with files for every attribute with `conversion` for `core.autocrlf`, and returns for how many it says that all parts were taken.
fn count_checked(conversion: &str, mut check: impl FnMut(&RandomFile, &mut DeterministicRandom) -> Checked<bool>) -> Checked<usize> {
    let mut random = DeterministicRandom::default();
    let mut count = 0;
    for attribute in ATTRIBUTES {
        for _ in 0..FILES_PER_SETTING {
            let file = RandomFile::new(conversion, attribute, &mut random)?;
            count += usize::from(check(&file, &mut random)?);
        }
    }
    Ok(count)
}

/// Stages the parts of `file` one after the other. Returns whether all were staged, and not refused because Git stores other lines than the file has.
fn stage_all(file: &RandomFile, random: &mut DeterministicRandom) -> Checked<bool> {
    let (seen, _) = file.committed()?;
    let on_disk = file.on_disk()?;
    let mut parts = parts_of(&seen, &on_disk, ComparedSide::Left, random)?;
    let part_count = parts.len();
    while let Some(part) = parts.pop() {
        let (before, whole) = (file.staged_id()?, file.id_after_adding()?);
        let outcome = run(&file.repository, GitOperation::StagePart { part: part.into() });
        if let Some((_, message)) = failure(outcome.clone()) {
            let are_same = [file.stored_lines(&before)? == lines_of(&seen), file.stored_lines(&whole)? == lines_of(&on_disk)];
            file.check(are_same != [true, true], message.as_str())?;
            file.check(file.staged_id()? == before, "a refused part was written")?;
            return Ok(false);
        }
        file.check(outcome == DONE, "the operation did not succeed")?;
        if parts.is_empty() {
            file.check(file.staged_id()? == whole, "Git stages other bytes")?;
        }
    }
    Ok(part_count > 0)
}

/// Unstages the parts of `file`, all of which is staged, one after the other. Returns whether all were unstaged, and not refused because Git stores other lines
/// than a checkout has.
fn unstage_all(file: &RandomFile, random: &mut DeterministicRandom) -> Checked<bool> {
    file.repository.git(["add", "--", FILE])?;
    let committed = file.repository.git(["rev-parse", &format!("HEAD:{FILE}")])?;
    let ((left, _), (right, _)) = (file.committed()?, file.version(&format!(":{FILE}"))?);
    let mut parts = parts_of(&left, &right, ComparedSide::Right, random)?;
    let part_count = parts.len();
    while let Some(part) = parts.pop() {
        let before = file.staged_id()?;
        let outcome = run(&file.repository, GitOperation::UnstagePart { part: part.into() });
        if let Some((_, message)) = failure(outcome.clone()) {
            let are_same = [file.stored_lines(&before)? == lines_of(&right), file.stored_lines(&committed)? == lines_of(&left)];
            file.check(are_same != [true, true], message.as_str())?;
            file.check(file.staged_id()? == before, "a refused part was written")?;
            return Ok(false);
        }
        file.check(outcome == DONE, "the operation did not succeed")?;
    }
    file.check(part_count == 0 || file.staged_id()? == committed, "the staged version is not the committed one")?;
    Ok(part_count > 0)
}

/// Undoes the differences of `file` one after the other in its text. Returns whether there were some.
fn undo_all(file: &RandomFile, random: &mut DeterministicRandom) -> Checked<bool> {
    let (left, encoding) = file.committed()?;
    let mut document = TextBuffer::from_snapshot(file.on_disk()?);
    let mut undone_count = 0;
    for _ in 0..MOST_DIFFERENCES {
        let right = document.snapshot();
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).ok_or("nobody stops the comparison")?;
        let Some(last) = comparison.difference_count().checked_sub(1) else { break };
        let part = comparison.part_of_difference(random.usize_in(0..=last), &ChosenLines::All).ok_or("the difference is there")?;
        document.apply(&edits_with_lines_of(&right, part.right_lines, &left, part.left_lines))?;
        undone_count += 1;
    }
    if undone_count == 0 {
        return Ok(false);
    }
    fs::remove_file(file.repository.path(FILE))?;
    file.repository.git(["checkout", "HEAD", "--", FILE])?;
    let written = encoding.try_encode(&document.snapshot().to_text()).ok();
    file.check(written == fs::read(file.repository.path(FILE)).ok(), "a checkout writes other bytes")?;
    Ok(true)
}

/// Covers COMPARE-080 and COMPARE-086: the last part that is staged makes the staged version what `git add` makes it.
#[test]
fn stage_part_when_every_part_is_staged_in_any_order_should_give_what_git_stages() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, stage_all).expect("every file ends with the bytes of Git");

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were staged with {conversion}");
    }
}

/// Covers COMPARE-081 and COMPARE-086: the last part that is unstaged makes the staged version that of the last commit.
#[test]
fn unstage_part_when_every_part_is_unstaged_in_any_order_should_give_the_committed_version() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, unstage_all).expect("every file ends with the bytes of Git");

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were unstaged with {conversion}");
    }
}

/// Covers COMPARE-082 and COMPARE-086: the last difference that is undone makes the text the version at the left as a checkout writes it.
#[test]
fn edits_with_lines_of_when_every_difference_is_undone_in_any_order_should_give_what_a_checkout_writes() {
    for conversion in CONVERSIONS {
        // Act
        let count = count_checked(conversion, undo_all).expect("every file ends with the bytes of Git");

        // Assert
        assert!(count > ATTRIBUTES.len(), "only {count} files were undone with {conversion}");
    }
}

/// Covers COMPARE-086: a line with a character outside of ASCII comes into a staged version without one in the encoding of the file, also while other
/// differences are left, and what would be read as another text there is refused.
#[test]
fn stage_part_when_the_encodings_differ_should_write_right_bytes_or_refuse() {
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), true);
    let cases: [EncodingCase; 4] = [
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
        let (replaced, taken, white_space) = (line.clone(), line.clone(), WhiteSpaceAtEnds::Counted);
        let part =
            IndexPart { path: path.clone(), committed_path: path, seen, source, replaced, taken, around: line, white_space, detection, further: Vec::new() };
        let id_of = |bytes: &[u8]| repository.git_in(&repository.folder(), ["hash-object", "--stdin", "--no-filters"], bytes).ok();

        // Act
        let outcome = run(&repository, GitOperation::StagePart { part: part.into() });

        // Assert
        let staged = repository.git(["rev-parse", &format!(":{FILE}")]).ok();
        assert_eq!(staged, id_of(expected.unwrap_or(committed)), "case: {case}, {outcome:?}");
        assert_eq!(outcome == DONE, expected.is_some(), "case: {case}, {outcome:?}");
    }
}
