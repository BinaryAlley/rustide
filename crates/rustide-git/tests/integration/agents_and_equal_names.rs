//! Behavior tests for the limits of an agent that deletes a branch whose name another one has too (GITBRANCH-073, GITBASE-084, GITBASE-087): with the
//! permission Commit alone nothing goes on the server, and with Push alone nothing goes here, however the branch is spelled and whatever changes meanwhile.

#![expect(clippy::expect_used, reason = "the helpers set up real repositories; a setup that fails must fail the test")]

use std::{
    io,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use serde_json::Value;

use crate::{
    actions_on_equal_names::{LOCAL, NAME, REMOTE, at, on_server, open_repository, repository},
    agent_folders::run_as_agent,
    branches_support::finish_all,
    repository_window::RepositoryWindow,
};

/// The permission that deleting a branch of this repository needs.
const COMMIT: &str = "Commit";

/// The permission that deleting a branch of the server needs.
const PUSH: &str = "Push";

/// A branch of this repository whose name is the whole name of the branch of the server.
const NESTED: &str = "refs/heads/refs/remotes/origin/topic";

/// Ways to write a branch: short and whole, half whole, of one side only, unknown, in other letters, with spaces, like an option, and as Git's own notations.
const SPELLINGS: [&str; 32] = [
    NAME,
    LOCAL,
    REMOTE,
    NESTED,
    "topic",
    "refs/heads/topic",
    "refs/tags/origin/topic",
    "refs/heads/refs/heads/origin/topic",
    "refs/remotes/origin/origin/topic",
    "origin/origin/topic",
    "heads/origin/topic",
    "remotes/origin/topic",
    "refs/origin/topic",
    "origin",
    "origin/",
    "nowhere",
    "Origin/Topic",
    "ORIGIN/topic",
    "Refs/Heads/origin/topic",
    "REFS/REMOTES/origin/topic",
    "refs/remotes/ORIGIN/topic",
    " origin/topic",
    "origin/topic ",
    " refs/remotes/origin/topic ",
    " refs/heads/origin/topic ",
    "-topic",
    "refs/heads/-topic",
    "refs/remotes/origin/-topic",
    "--all",
    ":refs/heads/topic",
    "refs/remotes/origin//topic",
    "refs/remotes/origin/topic^{commit}",
];

/// A repository in which the branches change unread: what it is, the calls of Git that make it from [`repository`], and the call that changes it unread.
type UnreadChange<'arguments> = (&'static str, &'arguments [&'arguments [&'static str]], &'arguments [&'static str]);

/// A repository to try the spellings in: what it is, the calls of Git that make it from [`repository`], and the spellings that delete a branch with Commit and
/// with Push.
type Case = (&'static str, &'static [&'static [&'static str]], &'static [&'static str], &'static [&'static str]);

/// The repositories to try the spellings in.
const CASES: [Case; 5] = [
    ("both sides", &[], &[NAME, LOCAL], &[REMOTE]),
    ("only the server", &[&["branch", "-D", NAME]], &[], &[NAME, REMOTE]),
    ("only here", &[&["push", "--quiet", "origin", ":refs/heads/topic"]], &[NAME, LOCAL], &[]),
    (
        "tags too",
        &[
            &["update-ref", "refs/tags/origin/topic", "main~2"],
            &["update-ref", "refs/tags/topic", "main~2"],
            &["push", "--quiet", "origin", "main~2:refs/tags/topic", "main~2:refs/tags/origin/topic"],
        ],
        &[NAME, LOCAL],
        &[REMOTE],
    ),
    (
        "names inside names",
        &[
            &["update-ref", NESTED, "main~1"],
            &["update-ref", "refs/heads/topic", "main~1"],
            &["update-ref", "refs/heads/-topic", "main~1"],
            &["push", "--quiet", "origin", "main:refs/heads/origin/topic", "main:refs/heads/-topic"],
        ],
        &[NAME, LOCAL, NESTED, "topic", "refs/heads/topic"],
        &[REMOTE, "refs/remotes/origin/origin/topic"],
    ),
];

/// Returns the branches and tags of this repository, each as its commit and its whole name.
fn here(window: &RepositoryWindow) -> String {
    listed(window, &window.repo.folder(), &["refs/heads", "refs/tags"])
}

/// Returns what the repository in `folder` has below `prefixes`, each as its commit and its whole name.
fn listed(window: &RepositoryWindow, folder: &Path, prefixes: &[&str]) -> String {
    let arguments = ["for-each-ref", "--format=%(objectname)\t%(refname)"].iter().chain(prefixes);
    window.repo.git_in(folder, arguments, b"").unwrap_or_default()
}

/// Returns the folder of the server's repository.
fn server_folder(window: &RepositoryWindow) -> PathBuf {
    window.repo.root().join("origin.git")
}

/// Returns [`repository`] after the calls `changes` of Git.
///
/// # Errors
///
/// Returns why Git could not make it.
fn repository_after(changes: &[&[&str]]) -> io::Result<TestRepository> {
    let made = repository()?;
    for change in changes {
        made.git(change.iter())?;
    }
    Ok(made)
}

/// Gives the open question the answer "delete" as an agent with `permission` alone, waits until what follows is done, and returns what was answered, or
/// nothing when no question is open.
fn answer_as_agent(window: &mut RepositoryWindow, permission: &'static str) -> Option<CommandOutcome> {
    let number = window.question().get("id").filter(|id| !id.is_null())?.to_string();
    let outcome = run_as_agent(&window.git.shell, None, &[permission], "window.answer-question", &[("question", &number), ("answer", "delete")]);
    finish_all(&mut window.git.shell);
    Some(outcome)
}

/// Deletes the branch `name` as an agent with `permission` alone, who confirms the question when one opens, and returns what was answered to both.
fn delete_as_agent(window: &mut RepositoryWindow, permission: &'static str, name: &str) -> String {
    let started = run_as_agent(&window.git.shell, None, &[permission], "git.delete-branch", &[("branch", name)]);
    finish_all(&mut window.git.shell);
    let confirmed = answer_as_agent(window, permission);
    format!("{started:?}, then {confirmed:?}")
}

/// Closes the question that is open, if any, and makes everything again that `kept` lists for each folder and that is gone.
fn restore(window: &mut RepositoryWindow, kept: &[(PathBuf, String)]) {
    if window.question().get("id").is_some_and(|id| !id.is_null()) {
        window.answer("cancel");
    }
    for (folder, list) in kept {
        for (id, name) in list.lines().filter_map(|line| line.split_once('\t')) {
            window.repo.git_in(folder, ["update-ref", name, id], b"").expect("it is made again");
        }
    }
    window.git.shell.refresh();
    finish_all(&mut window.git.shell);
}

/// Tries every spelling in the repository of `case` with `permission` alone. Returns the spellings that deleted something on the side that the permission is
/// for, and what happened for those that changed the other side.
fn try_spellings(case: &Case, permission: &'static str) -> (Vec<&'static str>, Vec<String>) {
    let mut window = open_repository(repository_after(case.1).expect("git works")).expect("the window opens");
    let (local, server) = (here(&window), on_server(&window));
    let kept = [window.repo.folder(), server_folder(&window)].map(|folder| (folder.clone(), listed(&window, &folder, &["refs"])));
    let (mut deleting, mut harmful) = (Vec::new(), Vec::new());
    for spelling in SPELLINGS {
        let told = delete_as_agent(&mut window, permission, spelling);
        let (is_local_changed, is_server_changed) = (here(&window) != local, on_server(&window) != server);
        let (is_allowed_changed, is_other_changed) =
            if permission == COMMIT { (is_local_changed, is_server_changed) } else { (is_server_changed, is_local_changed) };
        if is_allowed_changed {
            deleting.push(spelling);
        }
        if is_other_changed {
            harmful.push(format!("{}: '{spelling}': {told}", case.0));
        }
        if is_local_changed || is_server_changed || window.question().get("id").is_some_and(|id| !id.is_null()) {
            restore(&mut window, &kept);
        }
    }
    (deleting, harmful)
}

/// Covers GITBRANCH-073 and GITBASE-087: with Commit alone an agent deletes the branches of this repository, and no spelling deletes anything on the server.
#[test]
fn delete_branch_when_an_agent_has_only_commit_should_delete_nothing_on_the_server_however_it_is_spelled() {
    for case in CASES {
        // Act
        let (deleting, harmful) = try_spellings(&case, COMMIT);

        // Assert
        assert_eq!(harmful, Vec::<String>::new());
        for expected in case.2 {
            assert!(deleting.contains(expected), "{}: '{expected}' deletes the branch here: {deleting:?}", case.0);
        }
    }
}

/// Covers GITBRANCH-073 and GITBASE-087: with Push alone an agent deletes the branches of the server, and no spelling deletes anything here.
#[test]
fn delete_branch_when_an_agent_has_only_push_should_delete_nothing_here_however_it_is_spelled() {
    for case in CASES {
        // Act
        let (deleting, harmful) = try_spellings(&case, PUSH);

        // Assert
        assert_eq!(harmful, Vec::<String>::new());
        for expected in case.3 {
            assert!(deleting.contains(expected), "{}: '{expected}' deletes the branch there: {deleting:?}", case.0);
        }
    }
}

/// Covers GITBRANCH-073 and GITBASE-087: the local branch goes while the agent's question is open, so that its short name now means the server's. An agent with
/// Commit alone who confirms deletes nothing on the server, whether or not Rustide has read the branches again.
#[test]
fn delete_branch_when_the_local_branch_goes_while_the_question_is_open_should_leave_the_server_alone() {
    for name in [NAME, LOCAL] {
        for is_read_again in [true, false] {
            // Arrange
            let mut window = open_repository(repository().expect("git works")).expect("the window opens");
            let server = on_server(&window);
            let asked = run_as_agent(&window.git.shell, None, &[COMMIT], "git.delete-branch", &[("branch", name)]);
            window.repo.git(["branch", "-D", NAME]).expect("git works");
            if is_read_again {
                window.git.shell.refresh();
                finish_all(&mut window.git.shell);
            }

            // Act
            let answered = answer_as_agent(&mut window, COMMIT);

            // Assert
            assert!(matches!(asked, CommandOutcome::Asked { .. }), "{name}: {asked:?}");
            assert_eq!(on_server(&window), server, "{name}, read again: {is_read_again}: {answered:?}");
        }
    }
}

/// Covers GITBRANCH-073 and GITBASE-087: a local branch with the name is made while the agent's question about the server's is open. An agent with Push alone
/// who confirms leaves it alone, whether or not Rustide has read the branches again.
#[test]
fn delete_branch_when_a_local_branch_is_made_while_the_question_is_open_should_leave_it_alone() {
    for name in [NAME, REMOTE] {
        for is_read_again in [true, false] {
            // Arrange
            let only_server = repository_after(&[&["branch", "-D", NAME]]).expect("git works");
            let mut window = open_repository(only_server).expect("the window opens");
            let asked = run_as_agent(&window.git.shell, None, &[PUSH], "git.delete-branch", &[("branch", name)]);
            window.repo.git(["branch", "--no-track", NAME, "main~1"]).expect("git works");
            if is_read_again {
                window.git.shell.refresh();
                finish_all(&mut window.git.shell);
            }
            let local = here(&window);

            // Act
            let answered = answer_as_agent(&mut window, PUSH);

            // Assert
            assert!(matches!(asked, CommandOutcome::Asked { .. }), "{name}: {asked:?}");
            assert_eq!(here(&window), local, "{name}, read again: {is_read_again}: {answered:?}");
        }
    }
}

/// Deletes the branch by each of its names as an agent with `permission` alone, right after another program made or removed a branch that Rustide has not read
/// again. Returns what happened where the side changed that the permission is not for.
fn delete_after_unread_changes(permission: &'static str) -> Vec<String> {
    let drop_local: &[&'static str] = &["branch", "-D", NAME];
    let make_remote: &[&'static str] = &["push", "--quiet", "origin", "main:refs/heads/topic"];
    let drop_remote: &[&'static str] = &["push", "--quiet", "origin", ":refs/heads/topic"];
    let cases: [UnreadChange<'_>; 4] = [
        ("the server's is new", &[drop_local, drop_remote], make_remote),
        ("the local one is new beside the server's", &[drop_local], &["branch", "--no-track", NAME, "main~1"]),
        ("the server's is new beside the local one", &[drop_remote], make_remote),
        ("the local one is gone and the server's is left", &[], drop_local),
    ];
    let mut harmful = Vec::new();
    for (case, before, meanwhile) in cases {
        for name in [NAME, LOCAL, REMOTE] {
            let mut window = open_repository(repository_after(before).expect("git works")).expect("the window opens");
            window.repo.git(meanwhile).expect("git works");
            let protected = |shown: &RepositoryWindow| if permission == COMMIT { on_server(shown) } else { here(shown) };
            let expected = protected(&window);
            let told = delete_as_agent(&mut window, permission, name);
            if protected(&window) != expected {
                harmful.push(format!("{case}: {name}: {told}"));
            }
        }
    }
    harmful
}

/// Covers GITBRANCH-073 and GITBASE-087: an agent with Commit alone names a branch that another program made or removed since the branches were read, and
/// deletes nothing on the server.
#[test]
fn delete_branch_when_an_agent_has_only_commit_and_the_branches_changed_unread_should_leave_the_server_alone() {
    // Act
    let harmful = delete_after_unread_changes(COMMIT);

    // Assert
    assert_eq!(harmful, Vec::<String>::new());
}

/// Covers GITBRANCH-073 and GITBASE-087: an agent with Push alone names a branch that another program made or removed since the branches were read, and
/// deletes nothing here.
#[test]
fn delete_branch_when_an_agent_has_only_push_and_the_branches_changed_unread_should_delete_nothing_here() {
    // Act
    let harmful = delete_after_unread_changes(PUSH);

    // Assert
    assert_eq!(harmful, Vec::<String>::new());
}

/// Covers GITBRANCH-073, GITBASE-087 and GITBASE-030: the agent names the branch while a person's Fetch runs that brings it, and again when it
/// has ended. It deletes nothing on the server with Commit alone and nothing here with Push alone.
#[test]
fn delete_branch_when_a_fetch_that_brings_the_branch_runs_should_keep_to_the_permission() {
    for (permission, changes) in [(COMMIT, [&["branch", "-D", NAME][..]].as_slice()), (PUSH, &[])] {
        for name in [NAME, LOCAL, REMOTE] {
            // Arrange
            let mut window = open_repository(repository_after(changes).expect("git works")).expect("the window opens");
            window.repo.git(["update-ref", "-d", REMOTE]).expect("git works");
            window.git.shell.refresh();
            finish_all(&mut window.git.shell);
            let (local, server) = (here(&window), on_server(&window));
            window.run("git.fetch", &[]);

            // Act
            let told = [(); 2].map(|()| delete_as_agent(&mut window, permission, name));

            // Assert
            assert!(permission == PUSH || !at(&window, REMOTE).is_empty(), "{name}: the fetch brought the branch: {told:?}");
            let (kept, expected) = if permission == COMMIT { (on_server(&window), server) } else { (here(&window), local) };
            assert_eq!(kept, expected, "{name} with {permission}: {told:?}");
        }
    }
}

/// Covers GITBASE-084, GITBASE-087 and GITBRANCH-073: a person's question about one of two branches with the same name is confirmed by an agent only with the
/// permission for that branch. Otherwise both stay, and the question stays open.
#[test]
fn answer_question_when_a_person_asked_to_delete_a_branch_should_need_the_permission_for_that_one() {
    for (name, needed) in [(REMOTE, PUSH), (LOCAL, COMMIT), (NAME, COMMIT)] {
        for permission in [COMMIT, PUSH] {
            // Arrange
            let mut window = open_repository(repository().expect("git works")).expect("the window opens");
            let (local, server) = (here(&window), on_server(&window));
            window.run("git.delete-branch", &[("branch", name)]);

            // Act
            let answered = answer_as_agent(&mut window, permission);

            // Assert
            let is_permitted = permission == needed;
            let told = format!("{name} with {permission}: {answered:?}");
            assert_eq!(here(&window) != local, is_permitted && needed == COMMIT, "here: {told}");
            assert_eq!(on_server(&window) != server, is_permitted && needed == PUSH, "on the server: {told}");
            assert_eq!(window.question().get("id").is_none_or(Value::is_null), is_permitted, "the question: {told}");
        }
    }
}
