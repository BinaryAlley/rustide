//! Integration tests for [`GitProgram`]: which repository it finds, and what it says when there is none that can be read.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_git::{GitProgram, GitVersion, RepositoryPath, RepositoryReader as _, RepositoryReading, fixtures::TestRepository};
use rustide_platform::{FolderDepth, FolderWatch};

use crate::reading::{read, snapshot, snapshot_from};

/// Writes a program into `repository`'s temporary folder that says it is Git 2.10.0, whatever it is asked, and returns its path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(windows)]
fn write_old_git(repository: &TestRepository) -> io::Result<PathBuf> {
    let path = old_git_path(repository);
    fs::write(&path, "@echo git version 2.10.0.windows.1\r\n")?;
    Ok(path)
}

/// Writes a program into `repository`'s temporary folder that says it is Git 2.10.0, whatever it is asked, and returns its path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(unix)]
fn write_old_git(repository: &TestRepository) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;

    let path = old_git_path(repository);
    fs::write(&path, "#!/bin/sh\necho git version 2.10.0\n")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

/// Returns where [`write_old_git`] writes its program.
fn old_git_path(repository: &TestRepository) -> PathBuf {
    repository.root().join(if cfg!(windows) { "old-git.cmd" } else { "old-git" })
}

/// Covers GITBASE-001: the first repository at or above the folder, with its path written as the folder's is.
#[test]
fn start_read_when_the_folder_is_inside_a_repository_should_find_the_nearest_one() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("src/Shop.App/Program.cs", "text").expect("the folder is writable");
    let inner = repository.path("tools/inner");
    fs::create_dir_all(inner.join("src")).expect("the folder is writable");
    repository.git_in(&inner, ["init", "--quiet"], b"").expect("git works");

    // Act
    let top_folders = [repository.folder(), repository.path("src/Shop.App"), inner.join("src")]
        .map(|folder| snapshot_from(&repository, &folder).map(|snapshot| snapshot.top_folder));

    // Assert
    assert_eq!(top_folders, [Ok(repository.folder()), Ok(repository.folder()), Ok(inner)]);
}

/// Makes `link` lead to `folder`. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(windows)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let status = Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, folder]).stdout(Stdio::null()).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("mklink did not work")) }
}

/// Makes `link` lead to `folder`.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

/// Covers GITBASE-001 for a solution that is opened through a link: the folders above the link have nothing to do with the repository.
#[test]
fn start_read_when_the_folder_is_a_link_into_a_repository_should_name_the_real_top_folder() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("src/Program.cs", "text").expect("the folder is writable");
    let link = repository.root().join("link");
    link_folder(&repository.path("src"), &link).expect("the folder can be linked");

    // Act
    let snapshot = snapshot_from(&repository, &link).expect("the repository can be read");

    // Assert
    assert_eq!(fs::canonicalize(&snapshot.top_folder).ok(), fs::canonicalize(repository.folder()).ok());
    assert_eq!(snapshot.top_folder.file_name(), repository.folder().file_name());
    assert!(!snapshot.top_folder.to_string_lossy().starts_with(r"\\?\"), "it is shown to the user: {:?}", snapshot.top_folder);
}

/// Covers GITBASE-004: a folder inside a repository's data belongs to a repository, but has no files to work on.
#[test]
fn start_read_when_the_folder_is_inside_the_repositorys_data_should_say_that_it_cannot_be_read() {
    // Arrange
    let repository = TestRepository::new().expect("git works");

    // Act
    let reading = read(&repository.program(), &repository.path(".git/info"));

    // Assert
    assert!(matches!(&reading, Some(RepositoryReading::Unreadable { message }) if !message.as_str().is_empty()), "{reading:?}");
}

/// Covers GITBASE-002: a linked worktree and a submodule are repositories whose data is elsewhere. The folders with the data are what has to be followed.
#[test]
fn start_read_when_the_data_is_elsewhere_should_name_the_folders_that_hold_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a").expect("git works");
    let library = repository.root().join("library");
    repository.git(["clone", "--quiet", ".", "../library"]).expect("git works");
    repository.git(["submodule", "--quiet", "add", "../library", "lib"]).expect("git works");
    let linked = repository.root().join("linked");
    repository.git(["worktree", "add", "--quiet", "-b", "other", "../linked"]).expect("git works");
    let data = repository.path(".git");
    let cases = [
        ("an ordinary repository", repository.folder(), "main", vec![data.clone()]),
        ("a linked worktree", linked, "other", vec![data.clone(), data.join("worktrees").join("linked")]),
        ("a submodule", repository.path("lib"), "main", vec![data.join("modules").join("lib")]),
        ("a clone", library, "main", vec![repository.root().join("library").join(".git")]),
    ];

    for (case, folder, branch, expected) in cases {
        // Act
        let snapshot = snapshot_from(&repository, &folder).expect("the repository can be read");

        // Assert
        let canonical = |folders: &[PathBuf]| {
            let mut paths: Vec<PathBuf> = folders.iter().map(|path| fs::canonicalize(path).expect("the folder is there")).collect();
            paths.sort();
            paths
        };
        assert_eq!(snapshot.top_folder, folder, "case: {case}");
        assert_eq!(snapshot.branch.as_deref(), Some(branch), "case: {case}");
        assert_eq!(canonical(&snapshot.data_folders), canonical(&expected), "case: {case}");
    }
}

/// Covers GITBASE-004.
#[test]
fn start_read_when_there_is_no_repository_should_say_so() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder is writable");
    // Git itself passes by an empty folder with this name.
    fs::create_dir_all(repository.path("empty/.git")).expect("the folder is writable");

    // Act
    let readings = [repository.folder(), repository.path("empty")].map(|folder| read(&repository.program(), &folder));

    // Assert
    assert_eq!(readings, [Some(RepositoryReading::NoRepository), Some(RepositoryReading::NoRepository)]);
}

/// Covers GITBASE-098, "No repository without `.git`": Git itself takes these ordinary files, which an agent may write, for a repository and does what their
/// `config` says.
#[test]
fn start_read_when_ordinary_files_look_like_a_repository_should_not_read_them_as_one() {
    for is_in_a_repository in [false, true] {
        // Arrange
        let repository = if is_in_a_repository { TestRepository::new() } else { TestRepository::without_repository() }.expect("git works");
        repository.write("trap/HEAD", "ref: refs/heads/main\n").expect("the folder is writable");
        repository.write("trap/config", "[core]\n\trepositoryformatversion = 0\n\tworktree = .\n").expect("the folder is writable");
        repository.write("trap/src/a.txt", "a").expect("the folder is writable");
        for folder in ["trap/objects", "trap/refs"] {
            fs::create_dir_all(repository.path(folder)).expect("the folder is writable");
        }

        for folder in ["trap", "trap/src"] {
            // Act
            let reading = read(&repository.program(), &repository.path(folder));

            // Assert
            assert!(reading.is_some(), "case: {folder}, in a repository: {is_in_a_repository}");
            if let Some(RepositoryReading::Ready(snapshot)) = reading {
                assert!(is_in_a_repository, "case: {folder}, read: {snapshot:?}");
                assert_eq!(snapshot.top_folder, repository.folder(), "case: {folder}, only the repository around it can be found");
            }
        }
    }
}

/// Covers the edge case of a solution whose folder the repository above it ignores.
#[test]
fn start_read_when_the_repository_above_ignores_the_folder_should_find_no_repository() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(".gitignore", "out/\n").expect("git works");
    repository.write("out/Generated/Generated.slnx", "<Solution />").expect("the folder is writable");

    // Act
    let reading = read(&repository.program(), &repository.path("out/Generated"));

    // Assert
    assert_eq!(reading, Some(RepositoryReading::NoRepository));
}

/// A repository that ignores everything it is not told to keep is still the repository of its own top folder.
#[test]
fn start_read_when_the_repository_ignores_everything_in_it_should_still_read_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write(".gitignore", "*\n").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository);

    // Assert
    assert_eq!(snapshot.map(|snapshot| (snapshot.top_folder, snapshot.files)), Ok((repository.folder(), Vec::new())));
}

/// Covers GITBASE-004 and GITBASE-005: Git is looked for again with each read, so one that is installed meanwhile is found.
#[test]
fn start_read_when_git_is_missing_or_too_old_should_say_so_and_look_again_the_next_time() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let program = GitProgram::new(old_git_path(&repository));

    // Act
    let missing = read(&program, &repository.folder());
    write_old_git(&repository).expect("the folder is writable");
    let old = read(&program, &repository.folder());

    // Assert
    let installed = GitVersion::parse("git version 2.10.0").expect("it is a version");
    assert_eq!(missing, Some(RepositoryReading::GitNotFound));
    assert_eq!(old, Some(RepositoryReading::GitTooOld { installed, needed: GitVersion::MINIMUM }));
}

/// Covers GITBASE-004 and the edge case of a folder that disappears: what is broken is never shown as "no repository" or "no changes".
#[test]
fn start_read_when_the_repository_is_broken_should_return_what_git_says() {
    // Arrange
    let cases: [(&str, &str, &str); 3] = [
        ("the data is gone", ".git", "gitdir: nowhere"),
        ("the index is damaged", ".git/index", "this is no index"),
        ("the configuration is wrong", ".git/config", "[broken"),
    ];

    for (case, name, text) in cases {
        let repository = if name == ".git" { TestRepository::without_repository() } else { TestRepository::new() }.expect("git works");
        repository.write(name, text).expect("the folder is writable");

        // Act
        let reading = read(&repository.program(), &repository.folder());

        // Assert
        assert!(matches!(&reading, Some(RepositoryReading::Unreadable { message }) if !message.as_str().is_empty()), "case: {case}: {reading:?}");
    }
}

/// Covers the edge case of a repository whose folder disappears, for example with a removed drive.
#[test]
fn start_read_when_the_folder_is_gone_should_say_that_it_cannot_be_read() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder is writable");

    // Act
    let reading = read(&repository.program(), &repository.path("removed"));

    // Assert
    assert!(matches!(&reading, Some(RepositoryReading::Unreadable { message }) if !message.as_str().is_empty()), "{reading:?}");
}

/// Covers GITBASE-006: Git's own variable for its tests makes it take the repository for another user's.
#[test]
fn start_read_when_the_repository_belongs_to_another_user_should_show_gits_message_and_change_no_setting() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let settings = fs::read_to_string(repository.user_configuration()).expect("the configuration is readable");
    let program = repository.program().with_variable("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");

    // Act
    let reading = read(&program, &repository.folder());

    // Assert
    assert!(matches!(&reading, Some(RepositoryReading::Unreadable { message }) if message.as_str().contains("safe.directory")), "{reading:?}");
    assert_eq!(fs::read_to_string(repository.user_configuration()).ok(), Some(settings));
}

/// Covers GITBASE-013: what is ignored as a whole is named, so that a change in it can be told cheaply. A folder with a file that Git knows is not.
#[test]
fn start_read_when_folders_are_ignored_should_name_them() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("bin/kept.txt", "kept").expect("the folder is writable");
    repository.git(["add", "bin/kept.txt"]).expect("git works");
    repository.write(".gitignore", "bin/\nobj/\n*.log\n").expect("the folder is writable");
    repository.write("bin/out.dll", "out").expect("the folder is writable");
    repository.write("src/obj/cache/a.txt", "a").expect("the folder is writable");
    repository.write("src/notes.log", "a").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    let folders: Vec<String> = snapshot.ignored_folders.iter().map(RepositoryPath::to_text).collect();
    assert_eq!(folders, ["src/obj"]);
}

/// Covers GITBASE-095: a read whose result nobody wants ends at once, with what Git started. The filter below keeps Git waiting for a minute, and the result
/// channel closes only when the read has ended.
#[test]
fn start_read_when_the_read_is_dropped_should_end_it_without_a_result() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "before").expect("git works");
    fs::create_dir_all(repository.root().join("signals")).expect("the folder is writable");
    let wait = "touch ../signals/started; count=0; while [ $count -lt 600 ]; do sleep 0.1; count=$((count+1)); done; touch ../signals/finished; cat";
    repository.git(["config", "filter.slow.clean", wait]).expect("git works");
    repository.write(".git/info/attributes", "a.txt filter=slow\n").expect("the folder is writable");
    repository.write("a.txt", "behind").expect("the folder is writable");
    let signals = repository.root().join("signals");
    let (mut watch, mut events) = FolderWatch::start().expect("folders can be watched");
    watch.watch(&signals, FolderDepth::FolderOnly).expect("the folder can be watched");
    let running = repository.program().start_read(&repository.folder());
    while !signals.join("started").exists() {
        gpui::block_on(events.next());
    }
    let result = running.result.clone();

    // Act
    drop(running);

    // Assert
    assert_eq!(result.recv_blocking().ok(), None);
    assert!(!signals.join("finished").exists(), "the read went on to its end");
}

/// Covers GITBASE-001 and GITBASE-002 next to GITBASE-098: every repository with a `.git` of its own is read, also when a file of this name leads to data in a
/// folder above the solution, and by a Git that does not know `safe.bareRepository`.
#[test]
fn start_read_when_a_repository_has_an_entry_of_its_own_should_read_it_with_every_git() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("src/Program.cs", "text").expect("git works");
    repository.git(["clone", "--quiet", ".", "../library"]).expect("git works");
    repository.git(["submodule", "--quiet", "add", "../library", "lib"]).expect("git works");
    repository.git(["worktree", "add", "--quiet", "-b", "other", "../linked"]).expect("git works");
    let root = repository.root();
    repository.git(["clone", "--quiet", "--separate-git-dir", "../data", ".", "../separate"]).expect("git works");
    repository.git(["clone", "--quiet", "--bare", ".", "../around"]).expect("git works");
    repository.git_in(&root.join("around"), ["worktree", "add", "--quiet", "work", "main"], b"").expect("git works");
    repository.git(["clone", "--quiet", "--separate-git-dir", "../above-data", ".", "../above"]).expect("git works");
    fs::rename(root.join("above"), root.join("above-data").join("work")).expect("the folder is writable");
    fs::write(root.join("above-data").join("work").join(".git"), "gitdir: ..\n").expect("the folder is writable");
    let tops = [
        repository.folder(),
        repository.path("lib"),
        root.join("linked"),
        root.join("separate"),
        root.join("around").join("work"),
        root.join("above-data").join("work"),
    ];

    for (version, program) in [("installed", repository.program()), ("older", repository.older_program().expect("the folder is writable"))] {
        for top in &tops {
            for folder in [top.clone(), top.join("src")] {
                // Act
                let reading = read(&program, &folder);

                // Assert
                let found = match &reading {
                    Some(RepositoryReading::Ready(snapshot)) => Some(&snapshot.top_folder),
                    _ => None,
                };
                assert_eq!(found, Some(top), "case: {version} Git, {}, {reading:?}", folder.display());
            }
        }
    }
}
