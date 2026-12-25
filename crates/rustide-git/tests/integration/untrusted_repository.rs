//! Hostile-input tests for [`rustide_git::GitProgram`]: a repository from an unknown source names programs in its own configuration, and reading its state must
//! start none of them (specs/git/shared-behavior.md, edge cases; GITBASE-016).

use std::{fs, io, path::Path};

use rustide_git::{ChangeSection, RepositoryReading, fixtures::TestRepository};

use crate::reading::{files, read, snapshot};

/// A command, for any place in a configuration, that leaves the file `started` in the temporary folder around the repository.
fn marker_command(repository: &TestRepository) -> String {
    format!("touch '{}'; cat", marker_path(repository))
}

/// Returns the path of the file that [`marker_command`] leaves, as a shell takes it.
pub(crate) fn marker_path(repository: &TestRepository) -> String {
    repository.root().join("started").to_string_lossy().replace('\\', "/")
}

/// Returns whether a program of the repository was started, and forgets it.
pub(crate) fn was_started(repository: &TestRepository) -> bool {
    fs::remove_file(repository.root().join("started")).is_ok()
}

/// Makes a repository with two commits, a file that is changed and one that is staged, and attributes that name a way to show differences.
///
/// # Errors
///
/// Returns what failed.
fn prepared_repository() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.write(".gitattributes", "*.txt diff=custom\n")?;
    repository.commit_file("a.txt", "a\n")?;
    repository.commit_file("b.txt", "b\n")?;
    repository.write("a.txt", "x\n")?;
    repository.write("b.txt", "x\n")?;
    repository.git(["add", "b.txt"])?;
    Ok(repository)
}

/// Each of these names a program that some Git command runs by itself.
#[test]
fn start_read_when_the_repositorys_configuration_names_programs_should_start_none() {
    // Arrange
    let names = [
        "core.fsmonitor",
        "core.pager",
        "core.editor",
        "core.askPass",
        "core.sshCommand",
        "core.gitProxy",
        "core.alternateRefsCommand",
        "credential.helper",
        "diff.external",
        "diff.custom.command",
        "diff.custom.textconv",
        "gpg.program",
        "interactive.diffFilter",
        "pager.status",
        "pager.log",
        "pager.branch",
        "pager.for-each-ref",
        "sequence.editor",
        "uploadpack.packObjectsHook",
    ];

    for name in names {
        let repository = prepared_repository().expect("git works");
        repository.git(["config", name, &marker_command(&repository)]).expect("git works");
        repository.git(["config", "log.showSignature", "true"]).expect("git works");
        let _was_started_by_the_setup = was_started(&repository);

        // Act
        let snapshot = snapshot(&repository);

        // Assert
        assert!(!was_started(&repository), "reading started the program in {name}");
        assert_eq!(snapshot.as_ref().map(|snapshot| files(snapshot).len()), Ok(2), "case: {name}");
    }
}

/// An alias cannot take the place of one of Git's own commands, but it can when a command is misspelled or does not exist in an older Git.
#[test]
fn start_read_when_the_repository_has_aliases_should_start_none() {
    // Arrange
    let repository = prepared_repository().expect("git works");
    for name in ["status", "rev-parse", "rev-list", "for-each-ref", "check-ignore", "config", "log", "branch", "remote", "version", "symbolic-ref", "name-rev"]
    {
        repository.git(["config", &format!("alias.{name}"), &format!("!{}", marker_command(&repository))]).expect("git works");
    }

    // Act
    let snapshot = snapshot(&repository);

    // Assert
    assert!(!was_started(&repository), "reading started an alias");
    assert_eq!(snapshot.map(|snapshot| files(&snapshot).len()), Ok(2));
}

/// Hooks lie in the repository's data or in a folder that its configuration names.
#[test]
fn start_read_when_the_repository_has_hooks_should_start_none() {
    for folder in [".git/hooks", "shared hooks"] {
        // Arrange
        let repository = prepared_repository().expect("git works");
        if folder == "shared hooks" {
            repository.git(["config", "core.hooksPath", "shared hooks"]).expect("git works");
        }
        for hook in ["post-index-change", "fsmonitor-watchman", "query-watchman", "reference-transaction", "post-checkout", "pre-auto-gc"] {
            let path = repository.path(folder).join(hook);
            repository.write(&format!("{folder}/{hook}"), &format!("#!/bin/sh\ntouch '{}'\n", marker_path(&repository))).expect("the folder is writable");
            make_executable(&path);
        }
        // Git would write the index after comparing this file, which is when it runs a hook.
        repository.write("a.txt", "a\n").expect("the folder is writable");

        // Act
        let snapshot = snapshot(&repository);

        // Assert
        assert!(!was_started(&repository), "reading started a hook in {folder}");
        assert!(snapshot.is_ok_and(|snapshot| snapshot.files.iter().any(|changed| changed.section == ChangeSection::Staged)), "case: {folder}");
    }
}

/// Makes the file at `path` a program. Windows needs nothing for that.
#[cfg(windows)]
pub(crate) fn make_executable(_path: &Path) {}

/// Makes the file at `path` a program.
#[cfg(unix)]
pub(crate) fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("the file is there");
}

/// A submodule has a configuration of its own, and Git starts a second Git in it to see whether it changed.
#[test]
fn start_read_when_a_submodule_names_a_file_monitor_should_not_start_it() {
    // Arrange
    let repository = prepared_repository().expect("git works");
    repository.git(["clone", "--quiet", ".", "../library"]).expect("git works");
    repository.git(["submodule", "--quiet", "add", "../library", "lib"]).expect("git works");
    repository.git(["-C", "lib", "config", "core.fsmonitor", &marker_command(&repository)]).expect("git works");
    repository.write("lib/a.txt", "changed\n").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository);

    // Assert
    assert!(!was_started(&repository), "reading started the file monitor of the submodule");
    assert_eq!(snapshot.map(|snapshot| files(&snapshot).iter().filter(|(path, ..)| path == "lib").count()), Ok(2), "it is new and changed since");
}

/// A repository can say that a server has some of its content, and the address of a server can be a program. Git asks for that content when it compares a
/// deleted file with a new one to find out whether it was renamed, which is nothing Rustide may do by itself (GITBASE-016).
#[test]
fn start_read_when_content_is_missing_should_not_ask_the_server_for_it() {
    // Arrange
    let text = "a line that is long enough to be recognized\n".repeat(20);
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("old.txt", &text).expect("git works");
    let blob = repository.git(["rev-parse", "HEAD:old.txt"]).expect("git works");
    repository.git(["rm", "--quiet", "old.txt"]).expect("git works");
    repository.write("new.txt", &format!("{text}one more\n")).expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    let (folder, file_name) = blob.split_at(2);
    fs::remove_file(repository.path(&format!(".git/objects/{folder}/{file_name}"))).expect("the content is in a file of its own");
    let address = format!("ext::sh -c touch% {}", marker_path(&repository).replace(' ', "% "));
    for (name, value) in [
        ("core.repositoryFormatVersion", "1"),
        ("extensions.partialClone", "origin"),
        ("remote.origin.url", address.as_str()),
        ("remote.origin.promisor", "true"),
        ("remote.origin.partialCloneFilter", "blob:none"),
        ("protocol.ext.allow", "always"),
    ] {
        repository.git(["config", name, value]).expect("git works");
    }

    // Act
    let snapshot = snapshot(&repository);

    // Assert
    assert!(!was_started(&repository), "reading started the program in the address of the server");
    let paths = snapshot.map(|snapshot| snapshot.files.iter().map(|changed| (changed.path.to_text(), changed.section)).collect::<Vec<_>>());
    assert_eq!(
        paths,
        Ok(vec![("new.txt".to_owned(), ChangeSection::Staged), ("old.txt".to_owned(), ChangeSection::Staged)]),
        "without the content, the files are one that was added and one that was deleted"
    );
}

/// Covers GITBASE-036 for what a read says: an address in the configuration can hold a password, and Git repeats what it cannot read.
#[test]
fn start_read_when_git_repeats_an_address_should_not_show_its_secret() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder is writable");
    repository.write(".git", "gitdir: https://ada:s3cret@example.invalid/shop.git?token=t0ken\n").expect("the folder is writable");

    // Act
    let outcome = snapshot(&repository);

    // Assert
    let error = outcome.expect_err("there is no such folder");
    assert!(!error.contains("s3cret") && !error.contains("t0ken"), "{error}");
    assert!(error.contains("***"), "{error}");
}

/// Covers GITBASE-098, last point: Git takes a folder with these four entries for a repository, so anybody who can write ordinary files could name programs in
/// a configuration of their own.
#[test]
fn start_read_when_ordinary_files_look_like_a_repository_should_find_none() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder is writable");
    for (name, text) in [
        ("HEAD", "ref: refs/heads/main\n"),
        ("config", "[core]\n\trepositoryFormatVersion = 0\n\tbare = false\n\tworktree = .\n"),
        ("objects/info/note", ""),
        ("refs/heads/note", ""),
        ("src/Program.cs", "text\n"),
    ] {
        repository.write(name, text).expect("the folder is writable");
    }

    for (version, program) in [("installed", repository.program()), ("older", repository.older_program().expect("the folder is writable"))] {
        for folder in [repository.folder(), repository.path("src")] {
            // Act
            let reading = read(&program, &folder);

            // Assert
            assert!(matches!(reading, Some(RepositoryReading::NoRepository)), "case: {version} Git, {}, {reading:?}", folder.display());
        }
    }
}

/// Covers GITBASE-098, last point, for a solution in a folder that only looks like a repository and lies in a real one. Its configuration names a program that
/// Git would start to compare the changed file. Nothing of it may start, and the real repository is not shown for files that Git itself takes for others.
#[test]
fn start_read_when_a_folder_in_a_repository_looks_like_one_should_start_nothing_and_say_that_it_cannot_be_read() {
    // Arrange
    let repository = prepared_repository().expect("git works");
    let folder = repository.path("tools");
    repository.write("tools/src/Program.cs", "text\n").expect("the folder is writable");
    repository.write("tools/.gitattributes", "*.cs filter=any\n").expect("the folder is writable");
    for arguments in [&["init", "--quiet"][..], &["add", "--all"], &["commit", "--quiet", "--message", "first"]] {
        repository.git_in(&folder, arguments, b"").expect("git works");
    }
    for entry in ["HEAD", "objects", "refs", "index"] {
        fs::rename(folder.join(".git").join(entry), folder.join(entry)).expect("the folder is writable");
    }
    fs::remove_dir_all(folder.join(".git")).expect("the folder is writable");
    let configuration =
        format!("[core]\n\trepositoryFormatVersion = 0\n\tbare = false\n\tworktree = .\n[filter \"any\"]\n\tclean = \"{}\"\n", marker_command(&repository));
    repository.write("tools/config", &configuration).expect("the folder is writable");
    repository.write("tools/src/Program.cs", "TEXT\n").expect("the folder is writable");

    for (version, program) in [("installed", repository.program()), ("older", repository.older_program().expect("the folder is writable"))] {
        for solution_folder in [folder.clone(), folder.join("src")] {
            // Act
            let reading = read(&program, &solution_folder);

            // Assert
            let case = format!("{version} Git, {}", solution_folder.display());
            assert!(!was_started(&repository), "case: {case}, reading started the program");
            assert!(matches!(&reading, Some(RepositoryReading::Unreadable { message }) if !message.as_str().is_empty()), "case: {case}, {reading:?}");
        }
    }
}
