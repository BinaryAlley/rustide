//! Unit tests for [`WorkTreeBefore`], with the installed Git doing between two reads what an operation does.

use std::{collections::BTreeSet, fs, io, path::PathBuf, sync::Arc};

use rustide_testkit::Override;

use crate::{
    ChangeKind, ChangeSection, ChangedFile, RepositoryPath, RepositoryReader, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
    repository_state::RepositoryState,
    work_tree_before::{MAXIMUM_LOOKED_AT_COUNT, WorkTreeBefore},
};

/// What happens in a repository, and the files that are other ones afterwards.
struct ChangeCase {
    /// What the case is about.
    name: &'static str,
    /// Brings the repository, which has `a.cs` and `b.cs` in a commit, into the state before.
    prepare: fn(&TestRepository) -> io::Result<()>,
    /// Does what the operation does.
    change: fn(&TestRepository) -> io::Result<()>,
    /// The names of the files that are other ones afterwards.
    changed: &'static [&'static str],
}

/// Runs Git with `commands`, each with its arguments separated by spaces, one after the other.
fn run_all(repository: &TestRepository, commands: &[&str]) -> io::Result<()> {
    commands.iter().try_for_each(|command| repository.git(command.split(' ')).map(drop))
}

/// Reads `repository`.
fn read(repository: &TestRepository) -> RepositoryState {
    let running = repository.program().start_read(&repository.folder());
    let reading = running.result.recv_blocking().expect("the read ends");
    RepositoryState::Reading.after_read(Some(reading)).expect("a first read is always new")
}

/// Returns the files that are other ones in `repository` once `change` is done.
fn changed_by(repository: &TestRepository, change: impl FnOnce(&TestRepository) -> io::Result<()>) -> io::Result<BTreeSet<PathBuf>> {
    let before = WorkTreeBefore::look(Arc::new(read(repository)));
    change(repository)?;
    let committed = before.committed_differences(&repository.program());
    let after = read(repository);
    Ok(after.snapshot().map_or_else(Vec::new, |snapshot| before.changed_files(snapshot, &committed)).into_iter().collect())
}

/// What Git and the user's hooks can do.
const CASES: [ChangeCase; 7] = [
    ChangeCase {
        name: "a commit of changed files",
        prepare: |repository| repository.write("a.cs", "class Longer;\n"),
        change: |repository| run_all(repository, &["commit --quiet --all --message x"]),
        changed: &[],
    },
    ChangeCase {
        name: "a hook that writes the file that is committed, and another one",
        prepare: |repository| repository.write("a.cs", "class Longer;\n"),
        change: |repository| {
            repository.write("a.cs", "class Formatted;\n")?;
            repository.write("b.cs", "class FormattedToo;\n")?;
            run_all(repository, &["commit --quiet --all --message x"])
        },
        changed: &["a.cs", "b.cs"],
    },
    ChangeCase {
        name: "a file that is not tracked any more and is ignored",
        prepare: |_| Ok(()),
        change: |repository| {
            repository.write(".gitignore", "a.cs\n")?;
            run_all(repository, &["rm --quiet --cached a.cs"])
        },
        changed: &[".gitignore"],
    },
    ChangeCase {
        name: "files that are not ignored any more",
        prepare: |repository| {
            repository.write("ignored.cs", "class Ignored;\n")?;
            repository.write("out/inner/built.cs", "class Built;\n")?;
            repository.commit_file(".gitignore", "ignored.cs\nout/\n")
        },
        change: |repository| repository.write(".gitignore", "none\n"),
        changed: &[".gitignore"],
    },
    ChangeCase { name: "a renamed file", prepare: |_| Ok(()), change: |repository| run_all(repository, &["mv a.cs c.cs"]), changed: &["a.cs", "c.cs"] },
    ChangeCase { name: "a repository made inside", prepare: |_| Ok(()), change: |repository| run_all(repository, &["init --quiet inside"]), changed: &[] },
    ChangeCase {
        name: "a checkout that converts line endings",
        prepare: |repository| {
            run_all(repository, &["checkout --quiet -b other"])?;
            repository.commit_file("a.cs", "class Other;\nclass More;\n")?;
            run_all(repository, &["checkout --quiet main", "config core.autocrlf true"])
        },
        change: |repository| run_all(repository, &["checkout --quiet other"]),
        changed: &["a.cs"],
    },
];

/// Covers DIAG-016: what a hook writes counts, a commit alone changes nothing, both names of a renamed file count, and what Git says differently of a file that
/// is still the same does not count.
#[test]
fn changed_files_when_git_has_done_something_should_name_the_files_that_are_other_ones() {
    for case in CASES {
        // Arrange
        let repository = TestRepository::new().expect("git works");
        repository.write("b.cs", "class B;\n").expect("the folder is writable");
        repository.commit_file("a.cs", "class A;\n").expect("git works");
        (case.prepare)(&repository).expect(case.name);

        // Act
        let changed = changed_by(&repository, case.change).expect(case.name);

        // Assert
        assert_eq!(changed, case.changed.iter().map(|name| repository.path(name)).collect(), "case: {}", case.name);
    }
}

/// Covers DIAG-016: before the first commit there is nothing to compare with, so its files are told apart by the disk.
#[test]
fn changed_files_when_the_first_commit_is_made_should_name_only_what_was_written() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.cs", "class A;\n").expect("the folder is writable");
    repository.write("b.cs", "class B;\n").expect("the folder is writable");

    // Act
    let changed = changed_by(&repository, |changing| {
        changing.write("b.cs", "class Formatted;\n")?;
        run_all(changing, &["add --all", "commit --quiet --message first"])
    });

    // Assert
    assert_eq!(changed.expect("git works"), BTreeSet::from([repository.path("b.cs")]));
}

/// Covers DIAG-016: with too many changed files to look at each, all of them count, also those that may be the same.
#[test]
fn changed_files_when_too_many_had_changes_should_name_all_of_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let mut snapshots = RepositorySnapshotFixture::default();
    let mut snapshot_of = |count: usize| -> RepositorySnapshot {
        let files = (0..count).map(|index| ChangedFile {
            path: RepositoryPath::from_bytes(format!("{index:06}.cs").into_bytes()),
            old_path: None,
            section: ChangeSection::Changes,
            kind: ChangeKind::Modified,
        });
        snapshots.create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(folder.path().to_owned()),
            files: Override::Fixed(files.collect()),
            ..RepositorySnapshotOverrides::default()
        })
    };
    let counts = [MAXIMUM_LOOKED_AT_COUNT, MAXIMUM_LOOKED_AT_COUNT + 1];
    let known = counts.map(&mut snapshot_of);

    // Act
    let named = known.map(|snapshot| {
        let state = RepositoryState::Reading.after_read(Some(RepositoryReading::Ready(Box::new(snapshot.clone()))));
        state.map(|state| WorkTreeBefore::look(Arc::new(state)).changed_files(&snapshot, &[]).len())
    });

    // Assert
    assert_eq!(named, [Some(0), Some(MAXIMUM_LOOKED_AT_COUNT + 1)]);
}

/// Covers DIAG-016: when Git cannot compare the commits, the files that Git calls changed are still found.
#[test]
fn committed_differences_when_git_cannot_compare_should_be_empty() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let before = WorkTreeBefore::look(Arc::new(read(&repository)));

    // Act
    let differences = before.committed_differences(&repository.program());

    // Assert
    assert_eq!((before.top_folder().is_some(), differences), (true, Vec::new()));
}

/// Covers DIAG-016: a repository that could not be read has no files to compare.
#[test]
fn changed_files_when_nothing_was_read_before_should_be_empty() {
    // Arrange
    let before = WorkTreeBefore::look(Arc::new(RepositoryState::Reading));
    let after = RepositorySnapshotFixture::default().create();

    // Act
    let changed = before.changed_files(&after, &[]);

    // Assert
    assert_eq!((before.top_folder(), changed), (None, Vec::new()));
}

/// Covers DIAG-016: the files between two commits are named with all their folders, also in a deleted folder, and a commit that is none is refused.
#[test]
fn read_files_changed_since_when_called_should_compare_with_the_commit_that_is_checked_out() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("Gone/old.cs", "class Old;\n").expect("the folder is writable");
    repository.commit_file("same.cs", "class Same;\n").expect("git works");
    let first = repository.git(["rev-parse", "HEAD"]).expect("git works");
    fs::remove_dir_all(repository.path("Gone")).expect("the folder can be deleted");
    repository.commit_file("Größe/new.cs", "class New;\n").expect("git works");
    let program = repository.program();
    let names = |found: Result<Vec<RepositoryPath>, String>| found.map(|paths| paths.iter().map(RepositoryPath::to_text).collect::<BTreeSet<_>>());

    // Act
    let since_first = names(program.read_files_changed_since(&repository.folder(), Some(&first)));
    let all = names(program.read_files_changed_since(&repository.folder(), None));
    let refused = ["--output=stolen", ""].map(|commit| program.read_files_changed_since(&repository.folder(), Some(commit)));

    // Assert
    let text_of = |name: &str| RepositoryPath::from_bytes(name.as_bytes().to_vec()).to_text();
    assert_eq!(since_first, Ok(BTreeSet::from([text_of("Gone/old.cs"), text_of("Größe/new.cs")])));
    assert_eq!(all, Ok(BTreeSet::from([text_of("same.cs"), text_of("Größe/new.cs")])));
    assert!(refused.iter().all(Result::is_err) && !repository.path("stolen").exists());
}
