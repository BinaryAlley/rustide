//! Integration tests for reading two commits or two branches with the installed Git (COMPARE-073, COMPARE-074, COMPARE-106).

use std::fs;

use rustide_git::{ChangeKind, ComparedCommits, ComparedNames, ComparedWay, RepositoryPath, RepositoryReader as _, fixtures::TestRepository};

/// Returns a repository whose branches `main` and `feature` parted at the commit that has `shared.txt`, `old name.txt` and `gone.txt`: `main` has changed
/// `shared.txt` since, and `feature` has added `added.txt`, renamed `old name.txt` to `folder/new name.txt` and deleted `gone.txt`. `main` is checked out.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
pub(crate) fn repository_with_parted_branches() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("shared.txt", "shared\n").expect("git works");
    repository.commit_file("old name.txt", "one\ntwo\nthree\nfour\n").expect("git works");
    repository.commit_file("gone.txt", "gone\n").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("added.txt", "added\n").expect("git works");
    fs::create_dir_all(repository.path("folder")).expect("the folder is new");
    repository.git(["mv", "old name.txt", "folder/new name.txt"]).expect("git works");
    repository.git(["rm", "--quiet", "gone.txt"]).expect("git works");
    repository.git(["commit", "--quiet", "-m", "Move and delete"]).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.commit_file("shared.txt", "changed on main\n").expect("git works");
    repository
}

/// Reads what `names` names in `repository`.
fn read(repository: &TestRepository, names: ComparedNames) -> Result<ComparedCommits, String> {
    let running = repository.program().start_compared_read(&repository.folder(), names);
    running.result.recv_blocking().map_err(|error| error.to_string())?
}

/// Returns the names of two branches, compared the way `way`.
fn branches(base: &str, compare: &str, way: ComparedWay) -> ComparedNames {
    ComparedNames::Branches { base: base.to_owned(), compare: compare.to_owned(), way }
}

/// Returns the paths of the files that differ, the old path first where there is one.
fn paths(compared: &ComparedCommits) -> Vec<(Option<String>, String, ChangeKind)> {
    compared.files.iter().map(|file| (file.old_path.as_ref().map(RepositoryPath::to_shown_text), file.path.to_shown_text(), file.kind)).collect()
}

/// Returns the whole id of the commit that `name` stands for.
fn id_of(repository: &TestRepository, name: &str) -> String {
    repository.git(["rev-parse", name]).map_or_default(|id| id.trim().to_owned())
}

/// Returns the first eight characters of `id`.
fn shortened(id: &str) -> String {
    id.chars().take(8).collect()
}

#[test]
fn start_compared_read_when_branches_have_parted_should_leave_out_what_only_the_base_changed() {
    // Arrange
    let repository = repository_with_parted_branches();

    // Act
    let compared = read(&repository, branches("main", "feature", ComparedWay::SinceParted)).expect("both branches are there");

    // Assert
    let renamed = (Some("old name.txt".to_owned()), "folder/new name.txt".to_owned(), ChangeKind::Renamed);
    let expected = [(None, "added.txt".to_owned(), ChangeKind::Added), renamed, (None, "gone.txt".to_owned(), ChangeKind::Deleted)];
    assert_eq!(paths(&compared), expected);
    assert_eq!(compared.merge_base.as_deref(), Some(id_of(&repository, "main~1").as_str()));
    assert_eq!(compared.left_commit(), id_of(&repository, "main~1"));
    assert_eq!((compared.base.title(), compared.compare.title()), ("main".to_owned(), "feature".to_owned()));
    assert_eq!((compared.base.commit.id, compared.compare.commit.id), (id_of(&repository, "main"), id_of(&repository, "feature")));
    assert_eq!(compared.compare.commit.message, "Move and delete");
}

#[test]
fn start_compared_read_when_branches_are_compared_directly_should_have_what_only_the_base_changed() {
    // Arrange
    let repository = repository_with_parted_branches();

    // Act
    let compared = read(&repository, branches("main", "feature", ComparedWay::Direct)).expect("both branches are there");

    // Assert
    assert!(paths(&compared).contains(&(None, "shared.txt".to_owned(), ChangeKind::Modified)), "{compared:?}");
    assert_eq!(compared.left_commit(), id_of(&repository, "main"));
    assert_eq!(compared.merge_base, Some(id_of(&repository, "main~1")));
}

#[test]
fn start_compared_read_when_branches_have_nothing_in_common_should_compare_directly() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["checkout", "--quiet", "--orphan", "other"]).expect("git works");
    repository.git(["commit", "--quiet", "-m", "A start of its own"]).expect("git works");

    // Act
    let compared = read(&repository, branches("feature", "other", ComparedWay::SinceParted)).expect("both branches are there");

    // Assert
    assert_eq!((compared.merge_base.as_deref(), compared.way), (None, ComparedWay::Direct));
    assert_eq!(compared.left_commit(), id_of(&repository, "feature"));
}

#[test]
fn start_compared_read_when_both_branches_are_at_one_commit_should_find_no_file() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["branch", "same"]).expect("git works");

    // Act
    let compared = read(&repository, branches("main", "same", ComparedWay::SinceParted)).expect("both branches are there");

    // Assert
    assert!(compared.files.is_empty(), "{compared:?}");
    assert_eq!(compared.base.commit, compared.compare.commit);
}

#[test]
fn start_compared_read_when_a_branch_is_only_on_the_server_should_find_it() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["update-ref", "refs/remotes/origin/topic", "feature"]).expect("git works");

    // Act
    let compared = read(&repository, branches("main", "origin/topic", ComparedWay::SinceParted)).expect("both branches are there");

    // Assert
    assert_eq!(compared.compare.reference.as_deref(), Some("refs/remotes/origin/topic"));
    assert_eq!(compared.compare.title(), "origin/topic");
}

#[test]
fn start_compared_read_when_one_commit_comes_from_the_other_should_put_the_older_one_at_the_left() {
    // Arrange
    let repository = repository_with_parted_branches();
    let (older, newer) = (id_of(&repository, "feature~1"), id_of(&repository, "feature"));

    for names in [[older.clone(), newer.clone()], [newer.clone(), older.clone()], [shortened(&newer), shortened(&older).to_uppercase()]] {
        // Act
        let compared = read(&repository, ComparedNames::Commits(names.clone())).expect("both commits are there");

        // Assert
        assert_eq!((&compared.base.commit.id, &compared.compare.commit.id), (&older, &newer), "{names:?}");
        assert_eq!((compared.way, compared.left_commit()), (ComparedWay::Direct, older.as_str()), "{names:?}");
        assert_eq!(compared.base.title(), shortened(&older), "{names:?}");
    }
}

#[test]
fn start_compared_read_when_neither_commit_comes_from_the_other_should_put_the_one_committed_first_at_the_left() {
    // Arrange
    let repository = repository_with_parted_branches();
    let tree = id_of(&repository, "main^{tree}");
    let commit_at = |seconds: &str| {
        let commit = format!("tree {tree}\nauthor A <a@example.com> 1 +0000\ncommitter A <a@example.com> {seconds} +0000\n\nAt {seconds}\n");
        let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin"], commit.as_bytes());
        id.map_or_default(|text| text.trim().to_owned())
    };
    let (early, late) = (commit_at("1000000000"), commit_at("1000000001"));

    for names in [[early.clone(), late.clone()], [late.clone(), early.clone()]] {
        // Act
        let compared = read(&repository, ComparedNames::Commits(names)).expect("both commits are there");

        // Assert
        assert_eq!((&compared.base.commit.id, &compared.compare.commit.id), (&early, &late));
    }
}

#[test]
fn start_compared_read_when_a_name_is_unknown_should_refuse_it() {
    // Arrange
    let repository = repository_with_parted_branches();
    let main = id_of(&repository, "main");
    // A branch called like the beginning of an id stands for no commit.
    repository.git(["branch", "beef", "feature"]).expect("git works");
    let not_branches = ["", "nothing", "--all", "-h", "main~1", "HEAD", "ma*", "refs/heads/main", main.as_str(), "main\nfeature"];
    let not_commits = ["", "main", "HEAD~1", "--all", "abc", "0000000000000000000000000000000000000000", "beef", "main..feature"];

    for name in not_branches {
        for names in [branches(name, "feature", ComparedWay::SinceParted), branches("feature", name, ComparedWay::Direct)] {
            // Act
            let result = read(&repository, names);

            // Assert
            assert_eq!(result, Err(format!("There is no branch \"{name}\".")));
        }
    }
    for name in not_commits {
        // Act
        let result = read(&repository, ComparedNames::Commits([main.clone(), name.to_owned()]));

        // Assert
        assert_eq!(result, Err(format!("There is no commit \"{name}\".")));
    }
}

#[test]
fn start_compared_read_when_both_are_the_same_commit_should_say_so() {
    // Arrange
    let repository = repository_with_parted_branches();
    let main = id_of(&repository, "main");

    // Act
    let result = read(&repository, ComparedNames::Commits([main.clone(), shortened(&main)]));

    // Assert
    assert_eq!(result, Err("Both are the same commit, so there is nothing to compare.".to_owned()));
}

#[test]
fn start_compared_read_when_the_repository_names_programs_should_start_none() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mark = repository.root().join("started");
    let program = format!("echo started > '{}'", mark.to_string_lossy().replace('\\', "/"));
    repository.write(".git/info/attributes", "* diff=marked\n").expect("the file can be written");
    for setting in ["diff.external", "diff.marked.command", "diff.marked.textconv", "core.fsmonitor", "core.pager"] {
        repository.git(["config", setting, &program]).expect("git works");
    }

    // Act
    let result = read(&repository, branches("main", "feature", ComparedWay::Direct));

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(!mark.exists(), "a program of the repository was started");
}
