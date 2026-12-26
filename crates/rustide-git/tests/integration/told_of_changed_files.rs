//! Behavior tests for what the language host hears of the files that Git operations change (DIAG-016 in specs/editor/diagnostics.md): every file of the working
//! folder that is another one afterwards, whichever command did it, and nothing when no file changed. They run the installed Git in repositories of their own.

use std::{collections::BTreeSet, fs, io, thread, time::Duration};

use parking_lot::Mutex;
use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{LanguageHost, StateRegistry, StatusMessage, fixtures::expect_other_threads};
use rustide_workspace::{
    LanguageHostClient,
    fixtures::{FakeHostProcess, FakeLanguageHost, one_project_load},
};
use serde_json::Value;

use crate::{
    agent_folders::run_as_agent,
    branches_support::{load_branches, shell_with_repository},
    git_shell::GitShell,
};

/// What differs between `main` and `feature` in the repository of [`repository`]: a file with another text, one that only `main` has, and one that only
/// `feature` has. Both have `kept.cs` with the same text.
const DIFFERENT: [&str; 3] = ["a.cs", "gone.cs", "made.cs"];

/// An operation, and the files that it changes.
struct OperationCase {
    /// What the case is about.
    name: &'static str,
    /// Brings the repository from the state of [`repository`] into the one that the command starts from.
    prepare: fn(&TestRepository) -> io::Result<()>,
    /// The command. A question that it asks is answered so that it goes on.
    command: &'static str,
    /// The arguments of the command. The value `file:` and a name stands for the path of that file in the repository.
    arguments: &'static [(&'static str, &'static str)],
    /// The files that are other ones afterwards.
    changed: &'static [&'static str],
}

/// Runs Git with `commands`, each with its arguments separated by spaces, one after the other.
fn run_all(repository: &TestRepository, commands: &[&str]) -> io::Result<()> {
    commands.iter().try_for_each(|command| repository.git(command.split(' ')).map(drop))
}

/// Returns a repository on `main` with the branches `main` and `feature`, which differ in [`DIFFERENT`].
///
/// # Errors
///
/// Returns why it could not be made.
fn repository() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.write("kept.cs", "class Kept;\n")?;
    repository.write("gone.cs", "class Gone;\n")?;
    repository.commit_file("a.cs", "class Main;\n")?;
    run_all(&repository, &["checkout --quiet -b feature"])?;
    fs::remove_file(repository.path("gone.cs"))?;
    repository.write("made.cs", "class Made;\n")?;
    repository.commit_file("a.cs", "class Feature;\n")?;
    run_all(&repository, &["checkout --quiet main"])?;
    Ok(repository)
}

/// Changes `a.cs` and makes `new.cs`, and commits neither.
fn change_without_committing(repository: &TestRepository) -> io::Result<()> {
    repository.write("a.cs", "class Changed;\n")?;
    repository.write("new.cs", "class New;\n")
}

/// Commits another text of `a.cs` on `main`, which a merge with `feature` cannot join with that of `feature`.
fn commit_what_conflicts(repository: &TestRepository) -> io::Result<()> {
    repository.commit_file("a.cs", "class Conflicting;\n")
}

/// Starts merging `feature` into a `main` that conflicts with it, as Git leaves it: with the merge in progress.
fn stop_in_a_merge(repository: &TestRepository) -> io::Result<()> {
    commit_what_conflicts(repository)?;
    // Git fails, because of the conflict.
    let _conflict = repository.git(["merge", "--quiet", "feature"]).is_err();
    Ok(())
}

/// The commands that change files of the working folder.
const CHANGING: [OperationCase; 15] = [
    OperationCase {
        name: "checking out a branch",
        prepare: |_| Ok(()),
        command: "git.checkout-branch",
        arguments: &[("branch", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "stashing, with a new file",
        prepare: change_without_committing,
        command: "git.stash-all",
        arguments: &[],
        changed: &["a.cs", "new.cs"],
    },
    OperationCase {
        name: "popping a stash",
        prepare: |repository| {
            change_without_committing(repository)?;
            run_all(repository, &["stash push --quiet --include-untracked"])
        },
        command: "git.pop-stash",
        arguments: &[("stash", "stash@{0}")],
        changed: &["a.cs", "new.cs"],
    },
    OperationCase {
        name: "undoing the changes of a file",
        prepare: change_without_committing,
        command: "git.undo-changes",
        arguments: &[("path", "file:a.cs")],
        changed: &["a.cs"],
    },
    OperationCase {
        name: "deleting a new file",
        prepare: change_without_committing,
        command: "git.delete-changed-file",
        arguments: &[("path", "file:new.cs")],
        changed: &["new.cs"],
    },
    OperationCase {
        name: "merging by moving forward",
        prepare: |_| Ok(()),
        command: "git.merge-branch",
        arguments: &[("branch", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "a merge that stops at a conflict",
        prepare: commit_what_conflicts,
        command: "git.merge-branch",
        arguments: &[("branch", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase { name: "giving up a merge", prepare: stop_in_a_merge, command: "git.abort-operation", arguments: &[], changed: &DIFFERENT },
    OperationCase {
        name: "taking the other side of a conflict",
        prepare: stop_in_a_merge,
        command: "git.take-incoming",
        arguments: &[("path", "file:a.cs")],
        changed: &["a.cs"],
    },
    OperationCase {
        name: "rebasing",
        prepare: |repository| repository.commit_file("other.cs", "class Other;\n"),
        command: "git.rebase-onto-branch",
        arguments: &[("branch", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "a rebase that stops at a conflict",
        prepare: commit_what_conflicts,
        command: "git.rebase-onto-branch",
        arguments: &[("branch", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "resetting with the files",
        prepare: |_| Ok(()),
        command: "git.reset-branch",
        arguments: &[("commit", "feature"), ("mode", "delete-changes")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "reverting a commit",
        prepare: |repository| run_all(repository, &["merge --quiet --ff-only feature"]),
        command: "git.revert-commit",
        arguments: &[("commit", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "cherry-picking a commit",
        prepare: |repository| repository.commit_file("other.cs", "class Other;\n"),
        command: "git.cherry-pick-commit",
        arguments: &[("commit", "feature")],
        changed: &DIFFERENT,
    },
    OperationCase {
        name: "pulling",
        prepare: |repository| {
            run_all(
                repository,
                &[
                    "init --quiet --bare ../remote.git",
                    "remote add origin ../remote.git",
                    "push --quiet -u origin main",
                    "push --quiet origin feature:refs/heads/main",
                ],
            )
        },
        command: "git.pull",
        arguments: &[],
        changed: &DIFFERENT,
    },
];

/// How many of the cases one thread goes through. Most of the time of each is spent waiting for Git.
const CASES_IN_A_ROW: usize = 5;

/// The commands that change no file of the working folder.
const UNCHANGING: [OperationCase; 5] = [
    OperationCase { name: "staging", prepare: change_without_committing, command: "git.stage-all", arguments: &[], changed: &[] },
    OperationCase {
        name: "unstaging",
        prepare: |repository| {
            change_without_committing(repository)?;
            run_all(repository, &["add --all"])
        },
        command: "git.unstage-all",
        arguments: &[],
        changed: &[],
    },
    OperationCase { name: "making a branch", prepare: change_without_committing, command: "git.new-branch", arguments: &[("name", "topic")], changed: &[] },
    OperationCase {
        name: "resetting without the files",
        prepare: |repository| run_all(repository, &["checkout --quiet feature"]),
        command: "git.reset-branch",
        arguments: &[("commit", "main"), ("mode", "keep-changes")],
        changed: &[],
    },
    OperationCase {
        name: "a checkout that Git refuses",
        prepare: |repository| {
            repository.write("a.cs", "class Local;\n")?;
            repository.write("made.cs", "class InTheWay;\n")
        },
        command: "git.merge-branch",
        arguments: &[("branch", "feature")],
        changed: &[],
    },
];

/// The shell on a repository, with a language host that the test plays.
struct ToldShell {
    /// The shell.
    shell: GitShell,
    /// The client of the language host.
    client: LanguageHostClient,
    /// The language host.
    host: FakeHostProcess,
}

impl ToldShell {
    /// Opens `repository`, and starts the host.
    #[expect(clippy::expect_used, reason = "the stand-in for the host must start, or the test that asks for it fails")]
    fn new(repository: &TestRepository) -> Self {
        let mut shell = shell_with_repository(repository);
        load_branches(&mut shell);
        shell.run("git.close-branch-picker", &[]);
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        expect_other_threads(&shell.context);
        let host = fake_host.start_with_workspace(&client).expect("the host starts");
        shell.context.update(|app| LanguageHost::set(app, client.clone()));
        Self { shell, client, host }
    }

    /// Runs `command` with `arguments` to its end, answering a question so that it goes on, and returns the paths that the host was told of.
    #[expect(clippy::expect_used, reason = "what the client sends must arrive, or the test that asks for it fails")]
    fn run(&mut self, command: &'static str, arguments: &[(&str, &str)]) -> BTreeSet<String> {
        self.shell.run(command, arguments);
        let question = self.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        if let Some(number) = question.get("id").filter(|number| !number.is_null()) {
            let answers = question.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
            let going_on = answers.iter().find(|answer| answer.get("isWayOut") == Some(&Value::Bool(false)));
            let answer = going_on.and_then(|answer| answer.get("id")?.as_str()).unwrap_or_default().to_owned();
            self.shell.run("window.answer-question", &[("question", &number.to_string()), ("answer", &answer)]);
        }
        self.shell.finish_reading();
        self.host.told_changes(&self.client).expect("the client's messages arrive").concat().into_iter().collect()
    }
}

/// Returns the text of each file in the working folder of `repository`, by the path that the protocol has for it.
fn texts(repository: &TestRepository) -> BTreeSet<(String, String)> {
    let entries = fs::read_dir(repository.folder()).into_iter().flatten().filter_map(Result::ok);
    entries.filter_map(|entry| Some((entry.path().to_string_lossy().into_owned(), fs::read_to_string(entry.path()).ok()?))).collect()
}

/// Returns the paths of `names` in `repository`, as the protocol has them.
fn paths(repository: &TestRepository, names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| repository.path(name).to_string_lossy().into_owned()).collect()
}

/// Runs the command of `case`, and returns the files that were changed on the disk and those that the host was told of.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn run_case(case: &OperationCase) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let repository = repository().expect("git works");
    (case.prepare)(&repository).expect(case.name);
    let mut told_shell = ToldShell::new(&repository);
    let before = texts(&repository);
    let newest_stash = repository.git(["stash", "list", "--format=%H"]).expect("git works").lines().next().unwrap_or_default().to_owned();
    let values: Vec<(&str, String)> = case
        .arguments
        .iter()
        .map(|(name, value)| match value.strip_prefix("file:") {
            Some(file) => (*name, repository.path(file).to_string_lossy().into_owned()),
            None if *value == "stash@{0}" => (*name, newest_stash.clone()),
            None if *name == "commit" => (*name, repository.git(["rev-parse", *value]).expect("git works").trim().to_owned()),
            None => (*name, (*value).to_owned()),
        })
        .collect();
    let arguments: Vec<(&str, &str)> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let told = told_shell.run(case.command, &arguments);
    let changed = texts(&repository).symmetric_difference(&before).map(|(path, _)| path.clone()).collect();
    (paths(&repository, case.changed), changed, told)
}

/// Covers DIAG-016: each command names all the files that it wrote, made and deleted, also when it stops at a conflict, and none that it left as they were.
#[test]
fn operation_when_it_changes_files_should_tell_the_language_host_of_each() {
    // Act
    let results = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for cases in CHANGING.chunks(CASES_IN_A_ROW) {
            let ended = &results;
            scope.spawn(move || {
                for case in cases {
                    let result = run_case(case);
                    ended.lock().push((case.name, result));
                }
            });
        }
    });

    // Assert
    let mut wrong = Vec::new();
    for (name, (expected, changed, told)) in results.into_inner() {
        assert_eq!(changed, expected, "{name}: the command did something else than the test is about");
        if told != expected {
            wrong.push((name, told));
        }
    }
    assert!(wrong.is_empty(), "the host was told something else than the files that were changed: {wrong:#?}");
}

/// Covers DIAG-016: a command that leaves the files as they are tells nothing, also one that Git refuses.
#[test]
fn operation_when_it_changes_no_file_should_tell_nothing() {
    for case in UNCHANGING {
        // Act
        let (expected, changed, told) = run_case(&case);

        // Assert
        assert_eq!(changed, expected, "{}: the command did something else than the test is about", case.name);
        assert_eq!(told, expected, "{}", case.name);
    }
}

/// Covers DIAG-016: going to another branch and back tells of the same files each time, so that one that was gone counts again.
#[test]
fn checkout_branch_when_going_there_and_back_should_tell_of_the_files_each_time() {
    // Arrange
    let repository = repository().expect("git works");
    let mut told_shell = ToldShell::new(&repository);
    let expected = paths(&repository, &DIFFERENT);

    // Act
    let there = told_shell.run("git.checkout-branch", &[("branch", "feature")]);
    let back = told_shell.run("git.checkout-branch", &[("branch", "main")]);

    // Assert
    assert!(repository.path("gone.cs").exists() && !repository.path("made.cs").exists(), "the branches were not checked out");
    assert_eq!((there, back), (expected.clone(), expected));
}

/// Returns which of the files of [`repository`] the tree shows.
fn shown_files(shell: &GitShell, repository: &TestRepository) -> Vec<&'static str> {
    let tree = shell.context.read(|app| shell.solution.read(app).tree());
    let is_shown = |name: &&str| tree.as_ref().is_some_and(|shown| shown.project_of(&repository.path(name)).is_some());
    ["a.cs", "gone.cs", "kept.cs", "made.cs"].into_iter().filter(is_shown).collect()
}

/// Covers OUTSIDE-066, MCPOPTIONS-061 and MCPOPTIONS-065: a checkout brings new files into their project and takes those that are gone out of it. After one
/// that a person started the project is read again; after one that an agent started this waits for a person, and the status bar says so.
#[test]
fn checkout_branch_when_a_solution_is_open_should_bring_its_files_into_the_projects() {
    for is_agent in [false, true] {
        // Arrange
        let repository = repository().expect("git works");
        let mut told_shell = ToldShell::new(&repository);
        let load = one_project_load(&repository.folder(), &["a.cs", "gone.cs", "kept.cs"]);
        told_shell.shell.solution.update(&mut told_shell.shell.context, |service, context| service.open_load(load, context));
        told_shell.shell.finish_reading();
        load_branches(&mut told_shell.shell);
        told_shell.shell.run("git.close-branch-picker", &[]);
        let before = shown_files(&told_shell.shell, &repository);

        // Act
        if is_agent {
            let outcome = run_as_agent(&told_shell.shell, None, &[], "git.checkout-branch", &[("branch", "feature")]);
            assert!(matches!(outcome, CommandOutcome::Started { .. }), "the agent may check out: {outcome:?}");
            told_shell.shell.finish_reading();
        } else {
            told_shell.run("git.checkout-branch", &[("branch", "feature")]);
        }

        // Assert
        told_shell.host.told_changes(&told_shell.client).expect("the client's messages arrive");
        let has_evaluated = !told_shell.host.asked_evaluations().is_empty();
        let status = told_shell.shell.context.read(|app| StatusMessage::text(app).to_string());
        assert!(repository.path("made.cs").exists(), "the branch was not checked out");
        assert_eq!(before, ["a.cs", "gone.cs", "kept.cs"]);
        assert_eq!(shown_files(&told_shell.shell, &repository), ["a.cs", "kept.cs", "made.cs"], "by an agent: {is_agent}");
        assert_eq!(has_evaluated, !is_agent, "by an agent: {is_agent}");
        assert_eq!(status.contains("because an AI agent changed files"), is_agent, "{status}");
    }
}

/// Covers OUTSIDE-070 and OUTSIDE-073: a checkout that changes the solution file and a project file brings the new project into the solution, and only the new
/// and the changed one are read again.
#[test]
fn checkout_branch_when_it_changes_the_solution_and_a_project_should_read_both_again() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let solution = |further: &str| format!("<Solution><Project Path=\"Shop.csproj\" />{further}</Solution>");
    repository.write("Shop.slnx", &solution("")).expect("the file can be written");
    repository.commit_file("Shop.csproj", "<Project />\n").expect("git works");
    run_all(&repository, &["checkout --quiet -b feature"]).expect("git works");
    repository.write("Shop.slnx", &solution("<Project Path=\"Added.csproj\" />")).expect("the file can be written");
    repository.write("Added.csproj", "<Project />\n").expect("the file can be written");
    repository.commit_file("Shop.csproj", "<Project><!-- changed --></Project>\n").expect("git works");
    run_all(&repository, &["checkout --quiet main"]).expect("git works");
    let mut told_shell = ToldShell::new(&repository);
    let load = one_project_load(&repository.folder(), &[]);
    told_shell.shell.solution.update(&mut told_shell.shell.context, |service, context| service.open_load(load, context));
    told_shell.shell.finish_reading();
    load_branches(&mut told_shell.shell);
    told_shell.shell.run("git.close-branch-picker", &[]);

    // Act
    told_shell.run("git.checkout-branch", &[("branch", "feature")]);
    told_shell.shell.context.executor().advance_clock(Duration::from_secs(1));
    told_shell.shell.context.run_until_parked();

    // Assert
    told_shell.host.told_changes(&told_shell.client).expect("the client's messages arrive");
    let mut read = told_shell.host.asked_evaluations();
    read.sort();
    let paths = told_shell.shell.context.read(|app| told_shell.shell.solution.read(app).session().map(|session| session.solution().project_paths()));
    assert_eq!(paths.map(|named| named.len()), Some(2));
    assert_eq!(read, ["Added.csproj", "Shop.csproj"].map(|name| repository.path(name).to_string_lossy().into_owned()));
}

/// Covers DIAG-016: a file that is open has its text from the editor, so only the others are named.
#[test]
fn checkout_branch_when_a_changed_file_is_open_should_tell_only_of_the_others() {
    // Arrange
    let repository = repository().expect("git works");
    let mut told_shell = ToldShell::new(&repository);
    told_shell.client.open_document(&repository.path("a.cs"), &TextSnapshot::new("class Main;\n", TextVersion::default()));

    // Act
    let told = told_shell.run("git.checkout-branch", &[("branch", "feature")]);

    // Assert
    assert_eq!(told, paths(&repository, &["gone.cs", "made.cs"]));
}

/// Covers DIAG-016 and DIAG-044: a checkout that changes more files than one message may name tells of all of them, in folders too.
#[test]
fn checkout_branch_when_it_changes_thousands_of_files_should_tell_of_all_of_them() {
    // Arrange
    let repository = repository().expect("git works");
    let names: Vec<String> = (0..1_200).map(|number| format!("Folder{}/File{number}.cs", number % 7)).collect();
    repository.git(["checkout", "--quiet", "-b", "large"]).expect("git works");
    for name in &names {
        repository.write(name, "class Many;\n").expect("the folder is writable");
    }
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "many files"]).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut told_shell = ToldShell::new(&repository);

    // Act
    let told = told_shell.run("git.checkout-branch", &[("branch", "large")]);

    // Assert
    assert!(names.iter().all(|name| repository.path(name).exists()), "the branch was not checked out");
    let expected = paths(&repository, &names.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!((told.len(), told.difference(&expected).next()), (expected.len(), None));
}
