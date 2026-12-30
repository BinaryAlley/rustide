//! Tests of the sweep of comparisons for what staging and unstaging parts of a file writes into the index of a real repository, and for a compared file that is
//! deleted and comes back (COMPARE-051, COMPARE-080 to COMPARE-086).

use std::{fs, io, ops::Range};

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_git::{GitOperation, IndexPart, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_text::{EncodingDetection, LineIndex, TextEncoding, TextSnapshot, TextVersion, WhiteSpaceAtEnds};
use serde_json::{Value, json};

use crate::{
    git_operations::{failure, run},
    repository_window::RepositoryWindow,
};

/// The file that the tests are about.
const FILE: &str = "Cart.cs";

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

/// Returns a repository whose only commit has `committed` as [`FILE`], which is `on_disk` now.
fn repository_with(committed: &[u8], on_disk: &[u8]) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    fs::write(repository.path(FILE), committed)?;
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--message", "start"])?;
    fs::write(repository.path(FILE), on_disk)?;
    Ok(repository)
}

/// Returns the id of what is staged as [`FILE`].
fn staged_id(repository: &TestRepository) -> Option<String> {
    repository.git(["rev-parse", &format!(":{FILE}")]).ok()
}

/// Returns the id that Git gives `bytes` as they are.
fn id_of(repository: &TestRepository, bytes: &[u8]) -> Option<String> {
    repository.git_in(&repository.folder(), ["hash-object", "--stdin", "--no-filters"], bytes).ok()
}

/// Covers COMPARE-086: the first character outside of ASCII in a file of a code page goes into the index as the file has it, so that the staged version of a
/// file whose only difference was staged is the file.
#[test]
fn stage_part_when_a_file_of_a_code_page_gets_its_first_special_character_should_keep_its_encoding() {
    // Arrange
    let on_disk = b"one\ncaf\xE9\nend\n";
    let repository = repository_with(b"one\ntwo\nend\n", on_disk).expect("git works");
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), true);
    let chosen = IndexPart { detection, ..part(("one\ntwo\nend\n", lines(1, 2)), ("one\ncaf\u{e9}\nend\n", lines(1, 2))) };

    // Act
    let outcome = run(&repository, GitOperation::StagePart { part: chosen.into() });

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(staged_id(&repository), id_of(&repository, on_disk), "staged: {:?}", repository.git(["show", &format!(":{FILE}")]));
}

/// Covers COMPARE-086: in a file with different line endings a staged line has the one that the file has there, so that nothing but the chosen line differs.
#[test]
fn stage_part_when_the_line_endings_are_mixed_should_keep_that_of_the_line() {
    // Arrange
    let (committed, on_disk) = ("one\r\ntwo\nthree\nfour\n", "one\r\ntwo\nTHREE\nfour\n");
    let repository = repository_with(committed.as_bytes(), on_disk.as_bytes()).expect("git works");
    let chosen = part((committed, lines(2, 3)), (on_disk, lines(2, 3)));

    // Act
    let outcome = run(&repository, GitOperation::StagePart { part: chosen.into() });

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(staged_id(&repository), id_of(&repository, on_disk.as_bytes()));
}

/// Covers COMPARE-081 and COMPARE-086: when the only difference of a file with different line endings is unstaged, the staged version is that of the last
/// commit.
#[test]
fn unstage_part_when_the_line_endings_are_mixed_should_bring_the_committed_version_back() {
    // Arrange
    let (committed, changed) = ("one\r\ntwo\nthree\nfour\n", "one\r\ntwo\nTHREE\nfour\n");
    let repository = repository_with(committed.as_bytes(), changed.as_bytes()).expect("git works");
    repository.git(["add", "--all"]).expect("git works");
    let chosen = part((changed, lines(2, 3)), (committed, lines(2, 3)));

    // Act
    let outcome = run(&repository, GitOperation::UnstagePart { part: chosen.into() });

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(staged_id(&repository), id_of(&repository, committed.as_bytes()));
}

/// Covers COMPARE-080 and COMPARE-086: a file that Git only knows will be added gets the chosen lines, as any new file.
#[test]
fn stage_part_when_git_only_knows_that_the_file_will_be_added_should_stage_the_lines() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Other.cs", "other\n").expect("git works");
    repository.write(FILE, "one\ntwo\n").expect("the file can be written");
    repository.git(["add", "--intent-to-add", FILE]).expect("git works");
    let chosen = part(("", lines(0, 0)), ("one\ntwo\n", lines(0, 1)));

    // Act
    let outcome = run(&repository, GitOperation::StagePart { part: chosen.into() });

    // Assert
    assert_eq!(outcome, DONE);
    assert_eq!(repository.git(["diff", "--cached", "--name-only"]).ok().as_deref(), Some(FILE));
    assert_eq!(staged_id(&repository), id_of(&repository, b"one\n"));
}

/// Covers COMPARE-086: while another program holds the index, nothing is staged and it is said.
#[test]
fn stage_part_when_another_program_holds_the_index_should_change_nothing_and_say_so() {
    // Arrange
    let (committed, on_disk) = ("one\ntwo\n", "one\nTWO\n");
    let repository = repository_with(committed.as_bytes(), on_disk.as_bytes()).expect("git works");
    let before = staged_id(&repository);
    fs::write(repository.path(".git").join("index.lock"), "").expect("the lock can be written");
    let chosen = part((committed, lines(1, 2)), (on_disk, lines(1, 2)));

    // Act
    let outcome = run(&repository, GitOperation::StagePart { part: chosen.into() });

    // Assert
    assert!(failure(outcome).is_some_and(|(_, message)| !message.as_str().is_empty()), "the refusal is told");
    assert_eq!(staged_id(&repository), before);
}

/// Covers COMPARE-072 and GITHISTORY-050: the tab with the details of a commit goes on comparing the files of that commit when Git Changes shows another
/// repository by then.
#[test]
fn choose_commit_file_when_another_repository_is_shown_should_compare_the_file_of_the_commit() {
    // Arrange
    let [repository, other] = [(); 2].map(|()| TestRepository::new().expect("git works"));
    other.commit_file("Other.cs", "other\n").expect("git works");
    repository.commit_file("Start.cs", "start\n").expect("git works");
    repository.write("Alpha.cs", "alpha\n").expect("the file can be written");
    repository.commit_file("Zone.cs", "zone\n").expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    let (first, second) = (repository.folder(), other.folder());
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor can be registered");
    for folder in [&second, &first] {
        window.git.shell.open_solution(folder);
        window.git.shell.finish_reading();
    }
    window.show_repository().expect("the history is read");
    window.run("git.show-commit-details", &[("commit", &commit)]);
    window.wait_state("git.commit-files", |files| files["fileCount"] == json!(2));
    window.run("git.open-commit-details-in-new-tab", &[]);
    let is_of = |state: &Value, name: &str| state["right"]["path"].as_str().is_some_and(|path| path.ends_with(name));
    let before = window.wait_state("comparison.active", |state| is_of(state, "Alpha.cs"));
    let switched = window.run("git.switch-repository", &[("path", &second.to_string_lossy())]);
    let newest = other.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    window.git.shell.finish_reading();
    let shown = window.git.shell.repository();

    // Act
    window.run("git.choose-commit-file", &[("path", "Zone.cs")]);
    let after = window.wait_state("comparison.active", |state| is_of(state, "Zone.cs"));

    // Assert
    assert!(is_of(&before, "Alpha.cs"), "{before}");
    assert_eq!(switched, CommandOutcome::Completed);
    assert_eq!(shown["commit"], json!(newest), "{shown}");
    assert!(is_of(&after, "Zone.cs"), "{after}");
}

/// Covers COMPARE-051 and COMPARE-064: when a deleted file that is compared is there again, the side of the file is read again and shows it.
#[test]
fn comparison_of_changes_when_the_deleted_file_is_there_again_should_show_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(FILE, "one\ntwo\n").expect("git works");
    fs::remove_file(repository.path(FILE)).expect("the file is there");
    let mut window = RepositoryWindow::open_changes_only(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor can be registered");
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    window.run("git.compare-with-unmodified", &[("path", &path), ("section", "changes")]);
    let while_deleted = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(1));
    window.repo.write(FILE, "one\ntwo\nthree\n").expect("the file can be written");

    // Act
    window.run("git.refresh", &[]);
    let after = window.wait_state("comparison.active", |state| state["right"]["version"] == json!("workingTree"));

    // Assert
    assert_eq!(while_deleted["right"]["version"], json!("Does not exist"), "{while_deleted}");
    assert_eq!(after["right"]["version"], json!("workingTree"), "{after}");
}
