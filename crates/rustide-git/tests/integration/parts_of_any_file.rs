//! Integration tests for [`IndexPart`]: whatever the file is called, wherever it is, and whoever changes the index meanwhile, staging and unstaging lines
//! changes these lines and nothing else of the index (COMPARE-080 to COMPARE-083, COMPARE-086).

use std::{collections::BTreeMap, error::Error, fs, process::Command, sync::atomic::AtomicBool};

use rustide_git::{GitOperation, GitProgram, IndexPart, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_testkit::{DeterministicRandom, link_folder};
use rustide_text::{ChosenLines, ComparedSide, EncodingDetection, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use crate::git_operations::{failure, run, run_with};

/// What a helper of these tests returns, or why it could not.
type Checked<Value> = Result<Value, Box<dyn Error>>;

/// The file that most tests are about.
const FILE: &str = "Cart.cs";

/// The outcome of an operation that did what it should.
const DONE: Option<OperationOutcome> = Some(OperationOutcome::Succeeded { commit: None });

/// How many random files there are.
const FILE_COUNT: usize = 4;

/// How many times lines of each are staged or unstaged.
const STEP_COUNT: usize = 10;

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Returns the comparison of `left` and `right`.
fn compare(left: &TextSnapshot, right: &TextSnapshot, white_space: WhiteSpaceAtEnds) -> Checked<TextComparison> {
    Ok(TextComparison::try_new(left, right, white_space, &AtomicBool::new(false)).ok_or("nobody stops the comparison")?)
}

/// Returns the part of the file `name` that puts `chosen` of the difference number `index` of `comparison` into its text on `into`.
fn part_of(name: &str, comparison: &TextComparison, (index, chosen): (usize, &ChosenLines), into: ComparedSide) -> Checked<IndexPart> {
    let path = RepositoryPath::from_bytes(name.as_bytes().to_vec());
    let whole = comparison.difference(index).ok_or("the difference is there")?;
    let lines = comparison.part_of_difference(index, chosen).ok_or("the lines are in the difference")?;
    let (replaced, taken, around) = match into {
        ComparedSide::Left => (lines.left_lines, lines.right_lines, whole.right_lines),
        ComparedSide::Right => (lines.right_lines, lines.left_lines, whole.left_lines),
    };
    let (seen, source) = (comparison.text(into).clone(), comparison.text(into.other()).clone());
    let (white_space, detection) = (comparison.white_space(), EncodingDetection::default());
    Ok(IndexPart { path: path.clone(), committed_path: path, seen, source, replaced, taken, around, white_space, detection, further: Vec::new() })
}

/// Returns the operation that puts the first difference between `left` and `right` of the file `name` into `into`: staging into the left text, and unstaging
/// into the right one.
fn first_difference(name: &str, left: &str, right: &str, into: ComparedSide) -> Checked<GitOperation> {
    let comparison = compare(&snapshot(left), &snapshot(right), WhiteSpaceAtEnds::Counted)?;
    Ok(operation(part_of(name, &comparison, (0, &ChosenLines::All), into)?, into))
}

/// Returns the operation that puts `part` into the text on `into`.
fn operation(part: IndexPart, into: ComparedSide) -> GitOperation {
    let part = part.into();
    if into == ComparedSide::Left { GitOperation::StagePart { part } } else { GitOperation::UnstagePart { part } }
}

/// Returns all entries of the index by their paths.
fn entries(repository: &TestRepository) -> Checked<BTreeMap<String, String>> {
    let listed = repository.git(["ls-files", "--stage", "-z"])?;
    Ok(listed.split('\0').filter_map(|entry| entry.split_once('\t')).map(|(metadata, name)| (name.to_owned(), metadata.to_owned())).collect())
}

/// Returns the staged text of the file `name`.
fn staged_text(repository: &TestRepository, name: &str) -> Checked<String> {
    let entry = entries(repository)?.remove(name).ok_or("the file is staged")?;
    let id = entry.split(' ').nth(1).ok_or("the entry has an id")?.to_owned();
    let mut command = Command::new("git");
    repository.prepare(command.args(["cat-file", "blob", &id]).current_dir(repository.folder()));
    Ok(String::from_utf8(command.output()?.stdout)?)
}

/// Returns one of `choices`, or nothing when there are none.
fn one_of<'text>(choices: &[&'text str], random: &mut DeterministicRandom) -> &'text str {
    choices.get(random.usize_in(0..=choices.len().saturating_sub(1))).copied().unwrap_or_default()
}

/// Returns a random text with many equal lines, whose line breaks are of the kinds `breaks`, with one at the end or without.
fn random_text(breaks: &[&str], random: &mut DeterministicRandom) -> String {
    let lines = ["", "}", "{", "x", "}", ""];
    let mut text = String::new();
    for _ in 0..random.usize_in(1..=8) {
        text.push_str(one_of(&lines, random));
        text.push_str(one_of(breaks, random));
    }
    if random.usize_in(0..=1) == 0 {
        text.push_str("end");
    }
    text
}

/// Returns some lines of one of the differences of `comparison`: one, several or all.
fn random_lines(comparison: &TextComparison, random: &mut DeterministicRandom) -> Option<(usize, ChosenLines)> {
    let index = random.usize_in(0..=comparison.difference_count().checked_sub(1)?);
    let whole = comparison.difference(index)?;
    let (left, right) = (whole.left_lines.start.get()..whole.left_lines.end.get(), whole.right_lines.start.get()..whole.right_lines.end.get());
    let is_removed = left.len() > right.len();
    let lines = if is_removed { left } else { right };
    let start = random.usize_in(lines.start..=lines.end - 1);
    let end = if random.usize_in(0..=2) == 0 { random.usize_in(start + 1..=lines.end) } else { start + 1 };
    let chosen = LineIndex::new(start)..LineIndex::new(end);
    Some((index, if is_removed { ChosenLines::Removed(chosen) } else { ChosenLines::Added(chosen) }))
}

/// Returns how many lines, with their line breaks, went and how many came between `before` and `after`.
fn changed_line_counts(before: &str, after: &str) -> (usize, usize) {
    let [mut old, mut new] = [before, after].map(|text| text.split_inclusive('\n').collect::<Vec<_>>());
    while !old.is_empty() && old.first() == new.first() {
        old.remove(0);
        new.remove(0);
    }
    while !old.is_empty() && old.last() == new.last() {
        old.pop();
        new.pop();
    }
    (old.len(), new.len())
}

/// Returns a repository whose file has the text `committed` in the last commit and `on_disk` on the disk, beside another file.
fn repository_with(committed: &str, on_disk: &str) -> Checked<TestRepository> {
    let repository = TestRepository::new()?;
    repository.git(["config", "core.autocrlf", "false"])?;
    repository.write(FILE, committed)?;
    repository.write("Other.cs", "other\n")?;
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--message", "start"])?;
    repository.write(FILE, on_disk)?;
    Ok(repository)
}

/// Takes one whole difference after the other, in any order, until the staged version is the one on the disk when `into` is the left side, or the one of the
/// last commit when it is the right side. `shown` is that text. Returns whether every operation did what it should.
fn take_the_rest(
    (repository, program): (&TestRepository, &GitProgram),
    shown: &TextSnapshot,
    into: ComparedSide,
    random: &mut DeterministicRandom,
) -> Checked<bool> {
    loop {
        let text = snapshot(&staged_text(repository, FILE)?);
        let (left, right) = if into == ComparedSide::Left { (&text, shown) } else { (shown, &text) };
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted)?;
        let Some((index, _)) = random_lines(&comparison, random) else { return Ok(true) };
        let part = part_of(FILE, &comparison, (index, &ChosenLines::All), into)?;
        if run_with(program, repository, operation(part, into)) != DONE {
            return Ok(false);
        }
    }
}

/// Covers COMPARE-080 to COMPARE-083 and COMPARE-086: lines are staged from the comparison with the last commit and unstaged from that of the staged version,
/// in any order, with the program that has the note of what was taken before and with a new one. Each step changes no more lines than it takes, with their line
/// breaks, and no other file. In the end the whole is what `git add` gives, or the last commit.
#[test]
fn stage_part_when_lines_are_staged_and_unstaged_in_any_order_should_change_only_these() {
    let mut random = DeterministicRandom::default();
    let (mut taken_count, mut refused) = (0, BTreeMap::<String, usize>::new());
    for number in 0..FILE_COUNT {
        // Arrange
        let breaks: &[&str] = [&["\n"][..], &["\r\n"], &["\n", "\r\n"]][random.usize_in(0..=2)];
        let (committed, on_disk) = (random_text(breaks, &mut random), random_text(breaks, &mut random));
        let repository = repository_with(&committed, &on_disk).expect("git works");
        let start = entries(&repository).expect("the index can be read");
        repository.git(["add", "--", FILE]).expect("git works");
        let whole = entries(&repository).expect("the index can be read");
        repository.git(["reset", "--quiet"]).expect("git works");
        let (left, right) = (snapshot(&committed), snapshot(&on_disk));
        let mut program = repository.program();
        let case = format!("{committed:?} and {on_disk:?}");

        for step in 0..STEP_COUNT {
            if random.usize_in(0..=4) == 0 {
                program = repository.program();
            }
            let into = if random.usize_in(0..=2) == 0 { ComparedSide::Right } else { ComparedSide::Left };
            let before = staged_text(&repository, FILE).expect("the file is staged");
            let shown = if into == ComparedSide::Left { right.clone() } else { snapshot(&before) };
            let comparison = compare(&left, &shown, WhiteSpaceAtEnds::Counted).expect("the texts can be compared");
            let Some(chosen) = random_lines(&comparison, &mut random) else { continue };
            let part = part_of(FILE, &comparison, (chosen.0, &chosen.1), into).expect("the lines are there");
            let (goes, comes) = (part.replaced.end.get() - part.replaced.start.get(), part.taken.end.get() - part.taken.start.get());

            // Act
            let outcome = run_with(&program, &repository, operation(part, into));

            // Assert
            let after = staged_text(&repository, FILE).expect("the file is staged");
            let now = entries(&repository).expect("the index can be read");
            assert_eq!(now.get("Other.cs"), start.get("Other.cs"), "file {number}: {case}");
            if let Some((_, message)) = failure(outcome.clone()) {
                assert_eq!(before, after, "file {number}, step {step}: {case}: a refused part was written");
                *refused.entry(message.as_str().split('.').nth(1).unwrap_or_default().chars().take(60).collect()).or_default() += 1;
                continue;
            }
            assert_eq!(outcome, DONE, "file {number}: {case}");
            taken_count += 1;
            if now != whole && now != start {
                let (removed, added) = changed_line_counts(&before, &after);
                // The line above gets a line break or loses it when the last line comes or goes.
                assert!(removed <= goes + 1 && added <= comes + 1, "file {number}, step {step}: {case}: {chosen:?} into {into:?} made {after:?} of {before:?}");
            }
        }
        for (into, shown, expected) in [(ComparedSide::Left, &right, &whole), (ComparedSide::Right, &left, &start)] {
            assert_eq!(take_the_rest((&repository, &program), shown, into, &mut random).ok(), Some(true), "file {number}: {case} into {into:?}");
            assert_eq!(&entries(&repository).expect("the index can be read"), expected, "file {number}: {case} into {into:?}");
        }
    }
    assert!(taken_count > FILE_COUNT, "only {taken_count} parts were taken, and refused were {refused:?}");
}

/// Covers COMPARE-004 and COMPARE-086: an added empty line is staged from the comparison with the last commit, which goes on showing it, and then white space
/// at the ends of lines is ignored. The one difference that is left is the same change, shown at the line below, and the staged version is the whole file
/// already. Staging it puts one more line in, which the file does not have.
#[test]
fn stage_part_when_white_space_is_ignored_after_a_line_was_staged_should_not_stage_it_twice() {
    // Arrange
    let (committed, on_disk) = ("{\n    \nx\n}\n", "{\n\n    \nx\n}\n");
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(FILE, committed).expect("git works");
    repository.write(FILE, on_disk).expect("the file can be written");
    let (left, right, program) = (snapshot(committed), snapshot(on_disk), repository.program());
    let added_line = |white_space| {
        let whole = compare(&left, &right, white_space).expect("the texts can be compared").difference(0).expect("the difference is there");
        whole.right_lines.start.get()
    };
    assert!(added_line(WhiteSpaceAtEnds::Counted) < added_line(WhiteSpaceAtEnds::Ignored), "the same change is shown at the line below");
    let stage = |white_space| {
        let comparison = compare(&left, &right, white_space).expect("the texts can be compared");
        let part = part_of(FILE, &comparison, (0, &ChosenLines::All), ComparedSide::Left).expect("the difference is there");
        run_with(&program, &repository, operation(part, ComparedSide::Left))
    };
    let first = stage(WhiteSpaceAtEnds::Counted);
    let after_first = staged_text(&repository, FILE).expect("the file is staged");

    // Act
    let second = stage(WhiteSpaceAtEnds::Ignored);

    // Assert
    assert_eq!((first, after_first.as_str()), (DONE, on_disk));
    assert_eq!(staged_text(&repository, FILE).expect("the file is staged"), on_disk, "{second:?}");
}

/// Covers COMPARE-080, COMPARE-081 and COMPARE-086: a name that Git could take for something else is only a name, and files with similar ones stay as they are.
#[test]
fn stage_part_when_the_name_is_unusual_should_change_only_that_file() {
    let mut names =
        vec!["-n.cs", "--stdin", "a,b.cs", "100644,x.cs", "[a].cs", "!a.cs", "#a.cs", " a.cs", "it's.cs", "a b/-c,d.cs", "\u{e4}.cs", "HEAD", "0", "(top)a.cs"];
    if cfg!(unix) {
        names.extend(["\"a\".cs", "a\nb.cs", ":(top)a.cs", ":0:a.cs", "*.cs", "a\\b.cs", "a\tb.cs"]);
    }
    // Arrange
    let (committed, changed) = ("one\ntwo\n", "one\nTWO\n");
    let repository = TestRepository::new().expect("git works");
    for name in names.iter().chain(&["a.cs", "b.cs", "x.cs"]) {
        repository.write(name, committed).expect("the file can be written");
    }
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "start"]).expect("git works");
    let start = entries(&repository).expect("the index can be read");
    for name in names {
        repository.write(name, changed).expect("the file can be written");
        let differing = || -> Vec<String> {
            let now = entries(&repository).expect("the index can be read");
            assert_eq!(now.len(), start.len(), "name: {name}");
            now.into_iter().filter(|(path, entry)| start.get(path) != Some(entry)).map(|(path, _)| path).collect()
        };

        // Act
        let staged = run(&repository, first_difference(name, committed, changed, ComparedSide::Left).expect("there is a difference"));
        let after_staging = differing();
        let text = staged_text(&repository, name).expect("the file is staged");
        let unstaged = run(&repository, first_difference(name, committed, changed, ComparedSide::Right).expect("there is a difference"));

        // Assert
        assert_eq!((staged, after_staging, text.as_str()), (DONE, vec![name.to_owned()], changed), "name: {name}");
        assert_eq!((unstaged, differing()), (DONE, Vec::new()), "name: {name}");
    }
}

/// Covers COMPARE-086: a file in the folder of a submodule belongs to another repository, and a submodule is no file. Neither changes the index.
#[test]
fn stage_part_when_the_path_is_of_a_submodule_should_refuse_and_leave_the_index() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(FILE, "one\n").expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.git(["update-index", "--add", "--cacheinfo", &format!("160000,{commit},parts/lib")]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "submodule"]).expect("git works");
    let start = entries(&repository).expect("the index can be read");
    let inner = repository.path("parts/lib");
    fs::create_dir_all(&inner).expect("the folder can be made");
    repository.git_in(&inner, ["init", "--quiet"], b"").expect("git works");
    fs::write(inner.join("Inner.cs"), "one\ntwo\n").expect("the file can be written");
    for name in ["parts/lib/Inner.cs", "parts/lib", "parts"] {
        for into in [ComparedSide::Left, ComparedSide::Right] {
            let (left, right) = if into == ComparedSide::Left { ("", "one\ntwo\n") } else { ("one\ntwo\n", "") };

            // Act
            let outcome = run(&repository, first_difference(name, left, right, into).expect("there is a difference"));

            // Assert
            assert!(failure(outcome.clone()).is_some(), "name: {name}, {into:?}: {outcome:?}");
            assert_eq!(entries(&repository).expect("the index can be read"), start, "name: {name}, {into:?}");
        }
    }
}

/// Covers COMPARE-086: when a folder of the project gave way to a link to a folder elsewhere, lines of a file in it are staged only when `git add` would stage
/// that file too, and then as it does.
#[test]
fn stage_part_when_the_folder_is_a_link_should_do_what_git_does() {
    // Arrange
    let (committed, elsewhere) = ("one\ntwo\n", "one\nELSEWHERE\n");
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("src/Cart.cs", committed).expect("git works");
    let outside = repository.root().join("outside");
    fs::create_dir_all(&outside).expect("the folder can be made");
    fs::write(outside.join("Cart.cs"), elsewhere).expect("the file can be written");
    fs::remove_dir_all(repository.path("src")).expect("the folder can be removed");
    link_folder(&outside, &repository.path("src")).expect("the link can be made");
    let start = entries(&repository).expect("the index can be read");
    let whole = repository.git(["add", "--", "src/Cart.cs"]).ok().map(|_| entries(&repository).expect("the index can be read"));
    repository.git(["reset", "--quiet"]).expect("git works");

    // Act
    let outcome = run(&repository, first_difference("src/Cart.cs", committed, elsewhere, ComparedSide::Left).expect("there is a difference"));

    // Assert
    let expected = whole.clone().unwrap_or(start);
    assert_eq!(entries(&repository).expect("the index can be read"), expected, "{outcome:?}");
    assert_eq!(outcome == DONE, whole.is_some(), "{outcome:?}");
}

/// Covers COMPARE-086: another program changes the index while lines are being staged, here a filter of the repository. What it stages of other files stays,
/// and when it stages the same file, nothing is written over that.
#[test]
fn stage_part_when_the_index_changes_meanwhile_should_not_write_over_it() {
    for name in ["Other.cs", FILE] {
        // Arrange
        let (committed, changed) = ("one\ntwo\nend\n", "one\nTWO\nend\n");
        let repository = TestRepository::new().expect("git works");
        repository.commit_file("Other.cs", committed).expect("git works");
        repository.commit_file(FILE, committed).expect("git works");
        let object = repository.git_in(&repository.folder(), ["hash-object", "-w", "--stdin"], b"one\ntwo\nmeanwhile\n").expect("git works");
        repository.write(".gitattributes", &format!("{FILE} filter=meanwhile\n")).expect("the file can be written");
        let filter = format!("cat && unset GIT_INDEX_FILE && git update-index --cacheinfo 100644,{object},{name}");
        repository.git(["config", "filter.meanwhile.clean", &filter]).expect("git works");
        repository.write(FILE, changed).expect("the file can be written");
        let mut expected = entries(&repository).expect("the index can be read");
        expected.insert(name.to_owned(), format!("100644 {object} 0"));

        // Act
        let outcome = run(&repository, first_difference(FILE, committed, changed, ComparedSide::Left).expect("there is a difference"));

        // Assert
        let now = entries(&repository).expect("the index can be read");
        assert_eq!(now.get(name), expected.get(name), "changed meanwhile: {name}, {outcome:?}");
        assert_eq!(outcome == DONE, name != FILE, "changed meanwhile: {name}, {outcome:?}");
    }
}

/// Covers COMPARE-086: while another program holds the lock of the index, nothing is staged, the message says so, and the same lines can be staged afterwards.
#[test]
fn stage_part_when_the_index_is_locked_should_change_nothing_and_work_afterwards() {
    // Arrange
    let (committed, changed) = ("one\n}\nend\n", "one\n}\n}\nend\n");
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(FILE, committed).expect("git works");
    repository.write(FILE, changed).expect("the file can be written");
    let (start, lock, program) = (entries(&repository).expect("the index can be read"), repository.path(".git").join("index.lock"), repository.program());
    let stage = |used: &GitProgram| run_with(used, &repository, first_difference(FILE, committed, changed, ComparedSide::Left).expect("there is a difference"));
    fs::write(&lock, "").expect("the lock can be made");

    // Act
    let refused = stage(&program);
    let after_refusal = entries(&repository).expect("the index can be read");
    fs::remove_file(&lock).expect("the lock can be removed");
    let staged = stage(&program);

    // Assert
    assert!(failure(refused.clone()).is_some(), "{refused:?}");
    assert_eq!(after_refusal, start);
    assert_eq!((staged, staged_text(&repository, FILE).expect("the file is staged").as_str()), (DONE, changed));
}

/// Covers COMPARE-080: where file names ignore letter case, they do so for letters outside of ASCII too, and the index gets no second entry for a file that is
/// not in the last commit yet.
#[cfg(windows)]
#[test]
fn stage_part_when_another_letter_than_ascii_has_another_case_should_not_add_a_second_file() {
    // Arrange
    let (staged, changed) = ("one\ntwo\n", "one\nTWO\n");
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Other.cs", staged).expect("git works");
    repository.write("\u{dc}bung.cs", staged).expect("the file can be written");
    repository.git(["add", "--all"]).expect("git works");
    repository.write("\u{dc}bung.cs", changed).expect("the file can be written");
    let start = entries(&repository).expect("the index can be read");

    // Act
    let from_index = run(&repository, first_difference("\u{fc}bung.cs", staged, changed, ComparedSide::Left).expect("there is a difference"));
    let after_first = entries(&repository).expect("the index can be read");
    let as_new = run(&repository, first_difference("\u{fc}bung.cs", "", changed, ComparedSide::Left).expect("there is a difference"));

    // Assert
    let names = |found: &BTreeMap<String, String>| found.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&after_first), names(&start), "{from_index:?}");
    assert_eq!(names(&entries(&repository).expect("the index can be read")), names(&start), "{as_new:?}");
}
