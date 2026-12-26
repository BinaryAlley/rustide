//! Integration tests for what the installed Git tells of the versions in its index and of the ids of versions (COMPARE-051, COMPARE-071, COMPARE-076).

use std::io;

use rustide_git::{CommittedVersion, IndexStage, RepositoryPath, RepositoryReader, fixtures::TestRepository};
use rustide_text::EncodingDetection;

/// Returns `path` as Git has it.
fn place(path: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(path.as_bytes().to_vec())
}

/// Returns the text of `path` in `revision`, or what is there in its place.
fn text_of(repository: &TestRepository, revision: &str, path: &str) -> Result<String, CommittedVersion> {
    match repository.program().read_committed_version(&repository.folder(), revision, &place(path), EncodingDetection::default(), 1_000) {
        CommittedVersion::Text { file, .. } => Ok(file.text),
        other @ (CommittedVersion::NotText { .. } | CommittedVersion::TooLarge { .. } | CommittedVersion::NotThere | CommittedVersion::Unreadable { .. }) => {
            Err(other)
        }
    }
}

/// Returns a repository whose last commit, index and work tree each have their own text of `one [1].txt`.
///
/// # Errors
///
/// Returns why Git could not make it.
fn repository_with_a_staged_file() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.write("one [1].txt", "committed\n")?;
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--message", "first"])?;
    repository.write("one [1].txt", "staged\n")?;
    repository.git(["add", "--all"])?;
    repository.write("one [1].txt", "present\n")?;
    Ok(repository)
}

/// Returns a repository with a conflict in `clash.txt`, for which each stage has its own text.
///
/// # Errors
///
/// Returns why Git could not make it.
fn repository_in_conflict() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    let commit = |text: &str| {
        repository.write("clash.txt", text)?;
        repository.git(["add", "--all"])?;
        repository.git(["commit", "--quiet", "--message", text.trim()])
    };
    commit("common\n")?;
    repository.git(["branch", "other"])?;
    commit("ours\n")?;
    repository.git(["checkout", "--quiet", "other"])?;
    commit("theirs\n")?;
    repository.git(["checkout", "--quiet", "-"])?;
    // Git ends with an error, because there is a conflict.
    let _in_conflict = repository.git(["merge", "other"]);
    Ok(repository)
}

/// Covers COMPARE-071: the staged version is that of the index, not that of the commit or of the file, and it has no date.
#[test]
fn read_committed_version_when_asked_for_the_staged_one_should_read_the_index() {
    // Arrange
    let repository = repository_with_a_staged_file().expect("git works");

    // Act
    let staged = repository.program().read_committed_version(
        &repository.folder(),
        IndexStage::Staged.name(),
        &place("one [1].txt"),
        EncodingDetection::default(),
        1_000,
    );

    // Assert
    assert!(matches!(&staged, CommittedVersion::Text { file, date: None, .. } if file.text == "staged\n"), "{staged:?}");
    assert_eq!(text_of(&repository, "HEAD", "one [1].txt").as_deref(), Ok("committed\n"));
    assert_eq!(text_of(&repository, IndexStage::Staged.name(), "missing.txt"), Err(CommittedVersion::NotThere));
}

/// Covers COMPARE-076: a file in conflict has its three versions, and no staged one.
#[test]
fn read_committed_version_when_the_file_is_in_conflict_should_read_each_stage() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");

    for (stage, expected) in [(IndexStage::Common, "common\n"), (IndexStage::Ours, "ours\n"), (IndexStage::Theirs, "theirs\n")] {
        // Act
        let text = text_of(&repository, stage.name(), "clash.txt");

        // Assert
        assert_eq!(text.as_deref(), Ok(expected), "stage: {stage:?}");
    }
    assert_eq!(text_of(&repository, IndexStage::Staged.name(), "clash.txt"), Err(CommittedVersion::NotThere));
}

/// Covers COMPARE-051 and COMPARE-064: the id of a version is another one when its text is, and there is none for what does not exist.
#[test]
fn read_version_id_when_the_version_is_another_one_should_return_another_id() {
    // Arrange
    let repository = repository_with_a_staged_file().expect("git works");
    let id = |revision: &str, path: &str| repository.program().read_version_id(&repository.folder(), revision, &place(path)).expect("Git answers");

    // Act
    let (committed, staged) = (id("HEAD", "one [1].txt"), id(IndexStage::Staged.name(), "one [1].txt"));
    repository.git(["commit", "--quiet", "--message", "second"]).expect("git works");
    let committed_later = id("HEAD", "one [1].txt");

    // Assert
    assert!(committed.is_some() && staged.is_some() && committed != staged, "{committed:?}, {staged:?}");
    assert_eq!(committed_later, staged);
    for revision in ["HEAD", IndexStage::Staged.name(), IndexStage::Common.name()] {
        assert_eq!(id(revision, "missing.txt"), None, "revision: {revision}");
    }
}

/// Covers COMPARE-051: something that is no commit is not asked about.
#[test]
fn read_version_id_when_the_commit_looks_like_an_option_should_return_an_error() {
    // Arrange
    let repository = repository_with_a_staged_file().expect("git works");

    for commit in ["", "--all"] {
        // Act
        let id = repository.program().read_version_id(&repository.folder(), commit, &place("one [1].txt"));

        // Assert
        assert!(id.is_err(), "commit: {commit:?}, {id:?}");
    }
}

/// Covers COMPARE-072 and COMPARE-106: a commit is found by its id, also a short one, with its parents, and by nothing else that Git understands.
#[test]
fn find_commit_when_named_by_its_id_should_return_it_and_refuse_other_names() {
    // Arrange
    let repository = repository_with_a_staged_file().expect("git works");
    let first = repository.git(["rev-parse", "HEAD"]).expect("git works").trim().to_owned();
    repository.git(["commit", "--quiet", "--message", "second"]).expect("git works");
    let second = repository.git(["rev-parse", "HEAD"]).expect("git works").trim().to_owned();
    let find = |id: &str| repository.program().find_commit(&repository.folder(), id);

    // Act
    let by_id = find(&second);
    let by_short_id = find(second.get(..8).unwrap_or_default());

    // Assert
    assert_eq!(by_id.as_ref().map(|commit| (&commit.id, commit.parents.as_slice())), Ok((&second, [first].as_slice())));
    assert_eq!(by_short_id, by_id);
    for name in ["HEAD", "main", "HEAD~1", "--all", "", "0123456789abcdef0123456789abcdef01234567"] {
        assert!(find(name).is_err(), "name: {name:?}");
    }
}
