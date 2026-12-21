//! Integration tests for the sweep of stage 6 (specs/git/git-repository-window.md, GITHISTORY-001 to GITHISTORY-091; specs/git/branches.md,
//! GITBRANCH-010, GITBRANCH-033, GITBRANCH-040, GITBRANCH-062; specs/git/shared-behavior.md, GITBASE-011, GITBASE-063, GITBASE-093;
//! specs/git/fetch-pull-push.md, GITREMOTE-010; specs/shell/document-well.md, DOCWELL-040 and DOCWELL-041).

#![expect(
    clippy::expect_used,
    reason = "the tests run the installed Git in a temporary repository and open the windows; a setup that fails must fail the test"
)]

use std::{path::PathBuf, thread, time::Duration};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point, px};
use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    git_operations::run,
    repository_window::{DOCUMENT, RepositoryWindow, example_repository},
};

/// Returns the first eight characters of a commit id, as the window shows it.
fn short_of(id: &str) -> String {
    id.chars().take(8).collect()
}

/// Makes `repo` a repository whose `main` is pushed to a bare `origin` as its upstream, and returns the bare repository's path.
fn add_origin(repo: &TestRepository) -> PathBuf {
    let remote = repo.root().join("origin.git");
    repo.git_in(repo.root(), ["init", "--quiet", "--bare", remote.to_string_lossy().as_ref()], b"").expect("the bare repository is made");
    repo.git(["remote", "add", "origin", remote.to_string_lossy().as_ref()]).expect("the remote is added");
    repo.git(["push", "--quiet", "--set-upstream", "origin", "main"]).expect("main is pushed");
    remote
}

/// Waits for a question of any kind to be open and returns its state.
fn wait_question_any(window: &mut RepositoryWindow) -> Value {
    for _ in 0..2000 {
        window.git.window.run_until_parked();
        let asked = window.question();
        if asked.get("id").is_some_and(|id| !id.is_null()) {
            return asked;
        }
        thread::park_timeout(Duration::from_millis(2));
    }
    window.question()
}

/// Returns whether the link called `label` in the band state `links_key` (`incomingLinks` or `localLinks`) is enabled.
fn band_link_enabled(state: &Value, links_key: &str, label: &str) -> Option<bool> {
    state
        .pointer(&format!("/bands/{links_key}"))
        .and_then(Value::as_array)
        .and_then(|links| links.iter().find(|link| link.get("label").map(Value::as_str) == Some(Some(label))))
        .and_then(|link| link.get("isEnabled"))
        .and_then(Value::as_bool)
}

/// Returns whether the toolbar item of `command` in `state` is enabled.
fn toolbar_enabled(state: &Value, command: &str) -> Option<bool> {
    state
        .get("toolbar")
        .and_then(Value::as_array)
        .and_then(|items| items.iter().find(|item| item.get("command").map(Value::as_str) == Some(Some(command))))
        .and_then(|item| item.get("isEnabled"))
        .and_then(Value::as_bool)
}

/// Returns the row of `menu` with `command`, including rows inside submenus.
fn row_of(menu: &[Value], command: &str) -> Value {
    let mut pending: Vec<Value> = menu.to_vec();
    while let Some(row) = pending.pop() {
        if row.get("command").map(Value::as_str) == Some(Some(command)) {
            return row;
        }
        if let Some(rows) = row.get("rows").and_then(Value::as_array) {
            pending.extend(rows.iter().cloned());
        }
    }
    Value::Null
}

/// Returns a repository whose `main` has an octopus merge of three branches, which makes the graph four lanes wide.
fn octopus_repository() -> TestRepository {
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.commit_file("base.txt", "base\n").expect("the base commit");
    for branch in ["b", "c", "d", "e"] {
        repo.git(["checkout", "--quiet", "-b", branch]).expect("a branch is made");
        repo.commit_file(&format!("{branch}.txt"), branch).expect("the branch's commit");
        repo.git(["checkout", "--quiet", "main"]).expect("main is checked out again");
    }
    repo.git(["merge", "--quiet", "--no-edit", "b", "c", "d", "e"]).expect("the octopus merge");
    repo
}

/// Covers GITHISTORY-001, GITHISTORY-002, DOCWELL-040, DOCWELL-041 and GITCHANGES-023: opening the window twice keeps one tab, which has no tab color and
/// is not a file document, and its title names the repository and the branch.
#[test]
fn view_git_repository_when_called_twice_should_keep_one_tab_without_a_tab_color() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");

    // Act
    let second = window.run("view.git-repository", &[]);
    window.git.window.run_until_parked();
    let documents = window.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();

    // Assert
    assert!(matches!(second, CommandOutcome::Completed), "{second:?}");
    let entries: Vec<&Value> = documents
        .get("documents")
        .and_then(Value::as_array)
        .map_or_default(|entries| entries.iter().filter(|entry| entry.get("path").map(Value::as_str) == Some(Some(DOCUMENT))).collect());
    assert_eq!(entries.len(), 1, "the window is one tab: {documents}");
    let tab = entries.first().copied().unwrap_or(&Value::Null);
    assert_eq!(tab.get("title"), Some(&json!("Git Repository - Shop (main)")), "{tab}");
    assert_eq!(tab.get("isFile"), Some(&json!(false)), "{tab}");
    assert_eq!(tab.get("tabColor"), Some(&Value::Null), "DOCWELL-041: a document that is no file has no tab color: {tab}");
    assert_eq!(documents.get("active"), Some(&json!(DOCUMENT)), "{documents}");
}

/// Covers GITBRANCH-010 and GITHISTORY-001: Manage Branches opens the Git Repository window as a tab among the documents.
#[test]
fn manage_branches_when_called_should_open_the_repository_window() {
    // Arrange
    let mut window = RepositoryWindow::open_changes_only(example_repository()).expect("the window opens");

    // Act
    let outcome = window.run("git.manage-branches", &[]);
    let state = window.wait_until(|state| state.get("commitCount") == Some(&json!(3)) && state.get("isLoading") == Some(&json!(false)));
    let documents = window.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "Manage Branches opens the window: {outcome:?}");
    assert_eq!(state.get("title"), Some(&json!("Git Repository - Shop (main)")));
    assert_eq!(documents.get("active"), Some(&json!(DOCUMENT)), "{documents}");
}

/// Covers GITHISTORY-022: a filter turns the magnifier into a cross, and a click on the cross brings the whole history back.
#[test]
fn filter_history_when_the_cross_is_clicked_should_clear_the_filter_and_show_the_magnifier() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");

    // Act
    drop(window.run("git.set-history-filter", &[("text", "Order"), ("field", "message")]));
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1)));
    let cross_drawn = window.is_drawn("git-filter-history-cross");
    let magnifier_while_filtering = window.is_drawn("git-filter-history-magnifier");
    let cleared = window.click("git-filter-history-cross");
    let back = window.wait_history(|state| state.get("isFiltering") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));
    let magnifier_back = window.is_drawn("git-filter-history-magnifier");

    // Assert
    assert_eq!(filtered.get("commitCount"), Some(&json!(1)));
    assert!(cross_drawn && !magnifier_while_filtering, "the magnifier turns into a cross while the filter is on");
    assert!(cleared, "the cross is clickable");
    assert_eq!(back.get("commitCount"), Some(&json!(3)), "the whole history is back");
    assert!(magnifier_back, "the magnifier is back");
}

/// Covers GITHISTORY-033: the labels of a branch and a tag carry the tooltips that say what they are and their whole names.
#[test]
fn history_when_a_branch_and_a_tag_point_at_a_commit_should_give_their_labels_their_tooltips() {
    // Arrange
    let repo = example_repository();
    repo.git(["tag", "v1", "HEAD"]).expect("a tag at the newest commit");
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("commitCount") == Some(&json!(3)));
    let labels = state
        .get("commits")
        .and_then(Value::as_array)
        .and_then(|commits| commits.iter().find(|commit| commit.get("id") == Some(&json!(head))))
        .and_then(|commit| commit.get("labels"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Assert
    let tooltip_of = |kind: &str, name: &str| {
        labels
            .iter()
            .find(|label| label.get("kind") == Some(&json!(kind)) && label.get("name") == Some(&json!(name)))
            .and_then(|label| label.get("tooltip"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(tooltip_of("local-branch", "main"), "Local Branch: main", "{labels:?}");
    assert_eq!(tooltip_of("tag", "v1"), "Tag: v1", "{labels:?}");
}

/// Covers GITHISTORY-020: Go to Child is disabled at the newest commit and Go to Parent at the root, and each is enabled while the other direction exists.
#[test]
fn toolbar_when_the_selected_commit_moves_should_enable_go_to_child_and_parent_as_they_exist() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let root = repo.git(["rev-parse", "HEAD~2"]).expect("the root commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let at_newest = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(head)));
    drop(window.run("git.select-commit", &[("commit", &parent)]));
    let at_parent = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(parent)));
    drop(window.run("git.select-commit", &[("commit", &root)]));
    let at_root = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(root)));

    // Assert
    assert_eq!(toolbar_enabled(&at_newest, "git.go-to-child"), Some(false), "no newer commit above the newest: {at_newest}");
    assert_eq!(toolbar_enabled(&at_newest, "git.go-to-parent"), Some(true), "{at_newest}");
    assert_eq!(toolbar_enabled(&at_parent, "git.go-to-child"), Some(true), "{at_parent}");
    assert_eq!(toolbar_enabled(&at_parent, "git.go-to-parent"), Some(true), "{at_parent}");
    assert_eq!(toolbar_enabled(&at_root, "git.go-to-child"), Some(true), "{at_root}");
    assert_eq!(toolbar_enabled(&at_root, "git.go-to-parent"), Some(false), "no commit before the root: {at_root}");
}

/// Covers GITHISTORY-050: a double click on a commit shows its details, and a click on another commit changes the details to that one.
#[test]
fn history_double_click_when_another_commit_is_selected_should_change_the_details_to_it() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    window.double_click("git-history-row-3");
    let on_parent = window.wait_history(|state| state.pointer("/details/commit") == Some(&json!(parent)));
    window.click_at("git-history-row-2");
    let on_head = window.wait_history(|state| state.pointer("/details/commit") == Some(&json!(head)));

    // Assert
    assert_eq!(on_parent.pointer("/details/shortId"), Some(&json!(short_of(&parent))), "{on_parent}");
    assert_eq!(on_parent.get("selectedCommit"), Some(&json!(parent)));
    assert_eq!(on_head.pointer("/details/commit"), Some(&json!(head)), "selecting another commit changes the details: {on_head}");
    assert_eq!(on_head.get("selectedCommit"), Some(&json!(head)));
}

/// Covers GITHISTORY-051 and GITCHANGES-070: amending the message of the newest commit changes only the message and leaves staged changes staged.
#[test]
fn amend_message_when_commit_is_not_on_a_server_should_change_only_the_message_and_keep_staged_changes() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let tree = repo.git(["rev-parse", "HEAD^{tree}"]).expect("the tree of the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    window.repo.write("src/New.cs", "new\n").expect("a new file is written");
    window.repo.git(["add", "--all"]).expect("the new file is staged");

    // Act
    let outcome = window.run("git.amend-commit-message", &[("commit", &head), ("message", "A better message")]);
    let state = window.wait_history(|state| {
        state.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("message"))
            == Some(&json!("A better message"))
    });
    let new_tree = window.repo.git(["rev-parse", "HEAD^{tree}"]).unwrap_or_default();
    let staged = window.repo.git(["diff", "--cached", "--name-only"]).unwrap_or_default();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. } | CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(state.get("commitCount"), Some(&json!(3)), "the branch still has its three commits: {state}");
    assert_eq!(new_tree, tree, "the staged file is not part of the amended commit");
    assert!(staged.contains("src/New.cs"), "the new file stays staged: {staged}");
}

/// Covers GITREMOTE-010 and GITHISTORY-031: a branch that follows one on the server has all four band links enabled.
#[test]
fn history_band_links_when_branch_follows_a_server_branch_should_enable_all_four() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Fetch"), Some(true), "{state}");
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Pull"), Some(true), "{state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Push"), Some(true), "{state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Sync"), Some(true), "{state}");
}

/// Covers GITREMOTE-010 and GITHISTORY-031: when the branch follows no branch on the server, Pull and Sync are disabled while Fetch and Push are enabled.
#[test]
fn history_band_links_when_branch_follows_no_server_branch_should_disable_pull_and_sync() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.git(["branch", "--unset-upstream", "main"]).expect("the branch follows nothing now");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Fetch"), Some(true), "Fetch works without a followed branch: {state}");
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Pull"), Some(false), "GITREMOTE-010: {state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Push"), Some(true), "Push works without a followed branch: {state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Sync"), Some(false), "GITREMOTE-010: {state}");
}

/// Covers GITREMOTE-010 and GITHISTORY-031: for a branch that follows no branch on the server, incoming is 0, so no incoming commit is counted.
#[test]
fn history_band_when_branch_follows_no_server_branch_should_count_no_incoming_commits() {
    // Arrange
    let repo = example_repository();
    let remote = add_origin(&repo);
    let clone = repo.root().join("clone");
    repo.git_in(repo.root(), ["clone", "--quiet", remote.to_string_lossy().as_ref(), clone.to_string_lossy().as_ref()], b"").expect("a clone is made");
    repo.git_in(
        &clone,
        ["-c", "user.name=Ada Example", "-c", "user.email=ada@example.invalid", "commit", "--quiet", "--allow-empty", "--message", "From the server"],
        b"",
    )
    .expect("the server has a new commit");
    repo.git_in(&clone, ["push", "--quiet", "origin", "main"], b"").expect("the commit is pushed");
    repo.git(["fetch", "--quiet", "origin"]).expect("the fetched commit is known");
    repo.git(["branch", "--unset-upstream", "main"]).expect("the branch follows nothing now");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert_eq!(state.pointer("/bands/incomingCount"), Some(&json!(0)), "GITREMOTE-010: a branch that follows none has 0 incoming: {state}");
    assert_eq!(state.pointer("/bands/outgoingCount"), Some(&json!(0)), "{state}");
}

/// Covers GITHISTORY-013 and GITHISTORY-031: selecting a tag shows its history, whose incoming band counts no commit that the history does not show.
#[test]
fn history_when_a_tag_is_selected_should_not_count_incoming_commits_it_does_not_show() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.git(["tag", "v1", "HEAD~1"]).expect("a tag at the commit before the newest");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.select-branch", &[("branch", "v1")]);
    let state = window.wait_history(|state| {
        state.get("selectedBranch") == Some(&json!("tag:v1")) && state.get("commitCount") == Some(&json!(2)) && state.get("isLoading") == Some(&json!(false))
    });

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(state.pointer("/bands/incomingCount"), Some(&json!(0)), "the history of the tag has no incoming commit: {state}");
    assert!(state.get("commits").and_then(Value::as_array).is_some_and(|commits| commits.iter().all(|commit| commit.get("isIncoming") == Some(&json!(false)))));
}

/// Covers GITREMOTE-010 and GITHISTORY-031: with no branch checked out, only Fetch is enabled among the band links.
#[test]
fn history_band_links_when_no_branch_is_checked_out_should_disable_pull_push_and_sync() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.git(["checkout", "--quiet", "--detach", "HEAD"]).expect("a commit is checked out instead of a branch");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Fetch"), Some(true), "{state}");
    assert_eq!(band_link_enabled(&state, "incomingLinks", "Pull"), Some(false), "GITREMOTE-010: {state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Push"), Some(false), "GITREMOTE-010: {state}");
    assert_eq!(band_link_enabled(&state, "localLinks", "Sync"), Some(false), "GITREMOTE-010: {state}");
}

/// Covers GITBASE-011 and GITHISTORY-011: a branch made outside Rustide shows in the branch tree after Refresh.
#[test]
fn refresh_when_a_branch_was_made_outside_should_show_it_in_the_branch_tree() {
    // Arrange
    let repo = example_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.repo.git(["branch", "made-elsewhere"]).expect("a branch is made in a terminal");

    // Act
    drop(window.run("git.refresh", &[]));
    window.settle();
    let state = window.state();

    // Assert
    let keys: Vec<String> = state
        .get("treeRows")
        .and_then(Value::as_array)
        .map_or_default(|rows| rows.iter().filter_map(|row| row.get("key").and_then(Value::as_str).map(str::to_owned)).collect());
    assert!(keys.iter().any(|key| key == "branch:made-elsewhere"), "the new branch is in the tree: {keys:?}");
}

/// Covers GITHISTORY-031, GITHISTORY-032 and GITBASE-011: after a new local commit, the refreshed history marks it outgoing and counts it in the band.
#[test]
fn history_when_a_new_local_commit_appears_should_mark_it_outgoing_and_count_it() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    let before = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));
    assert_eq!(before.pointer("/bands/outgoingCount"), Some(&json!(0)), "{before}");
    window.repo.commit_file("src/New.cs", "new\n").expect("a local commit is made");

    // Act
    drop(window.run("git.refresh", &[]));
    let after = window.wait_history(|state| state.get("commitCount") == Some(&json!(4)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert_eq!(after.pointer("/bands/outgoingCount"), Some(&json!(1)), "the new commit is counted as outgoing: {after}");
    let newest = after.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).cloned().unwrap_or_default();
    assert_eq!(newest.get("isOutgoing"), Some(&json!(true)), "the new commit has the outgoing mark: {newest}");
}

/// Covers GITBASE-011, GITHISTORY-032 and GITHISTORY-091: an incoming commit that arrives from the server after the window opened is counted and marked.
#[test]
fn history_when_a_new_incoming_commit_arrives_should_mark_it_incoming_and_count_it() {
    // Arrange
    let repo = example_repository();
    let remote = add_origin(&repo);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    let before = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));
    assert_eq!(before.pointer("/bands/incomingCount"), Some(&json!(0)), "{before}");
    let clone = window.repo.root().join("clone");
    window
        .repo
        .git_in(window.repo.root(), ["clone", "--quiet", remote.to_string_lossy().as_ref(), clone.to_string_lossy().as_ref()], b"")
        .expect("a clone is made");
    window
        .repo
        .git_in(
            &clone,
            ["-c", "user.name=Ada Example", "-c", "user.email=ada@example.invalid", "commit", "--quiet", "--allow-empty", "--message", "From the server"],
            b"",
        )
        .expect("the server has a new commit");
    window.repo.git_in(&clone, ["push", "--quiet", "origin", "main"], b"").expect("the commit is pushed");

    // Act
    window.repo.git(["fetch", "--quiet", "origin"]).expect("the fetch brings the commit");
    drop(window.run("git.refresh", &[]));
    let after = window.wait_history(|state| state.get("commitCount") == Some(&json!(4)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert_eq!(after.pointer("/bands/incomingCount"), Some(&json!(1)), "the fetched commit is counted as incoming: {after}");
    let incoming = after
        .get("commits")
        .and_then(Value::as_array)
        .and_then(|commits| commits.iter().find(|commit| commit.get("message") == Some(&json!("From the server"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(incoming.get("isIncoming"), Some(&json!(true)), "the fetched commit has the incoming mark: {incoming}");
}

/// Covers GITBASE-051 and GITHISTORY-061: resetting a branch with Delete Changes asks first about unsaved documents, and Cancel leaves them and the branch.
#[test]
fn reset_branch_when_deleting_changes_with_an_unsaved_document_should_ask_about_saving_it_first() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let target = repo.git(["rev-parse", "HEAD~1"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    let path = window.repo.path("src/Order.cs");
    let document = window.git.shell.open_document(&path);
    document.update(&mut window.git.shell.context, |view, context| view.set_dirty(true, context));
    window.git.shell.context.run_until_parked();

    // Act
    let outcome = window.run("git.reset-branch", &[("commit", &target), ("mode", "delete-changes")]);
    let save_question = window.wait_question("git.save-before-replace");
    let listed = save_question.get("items").and_then(Value::as_array).map_or(0, Vec::len);
    drop(window.answer("dont-save"));
    drop(window.wait_question("git.reset-delete-changes"));
    drop(window.answer("cancel"));
    window.settle();
    let still_unsaved = window.git.shell.context.read(|app| document.read(app).has_unsaved_changes());
    let head_after = window.repo.git(["rev-parse", "HEAD"]).ok();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "the save question comes first: {outcome:?}");
    assert_eq!(listed, 1, "it lists the unsaved document: {save_question}");
    assert!(still_unsaved, "Cancel keeps the unsaved changes");
    assert_eq!(head_after.as_deref(), Some(head.as_str()), "Cancel leaves the branch where it is");
}

/// Covers GITHISTORY-017: Enter on a branch selects its history's first commit while the setting is off and checks it out once it is on.
#[test]
fn enter_on_a_branch_should_select_the_first_commit_off_and_check_it_out_on() {
    // Arrange
    let repo = example_repository();
    let feature = repo.git(["rev-parse", "feature/cart-total"]).expect("the branch's commit");
    let parent = repo.git(["rev-parse", "feature/cart-total~1"]).expect("the commit before it");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.wait_state("git.branches", |state| {
        state.get("isReading") == Some(&json!(false)) && state.get("branchCount").and_then(Value::as_u64).is_some_and(|count| count >= 2)
    });
    window.click_at("git-branches-row-2");
    drop(window.wait_history(|state| state.get("selectedBranch") == Some(&json!("branch:feature/cart-total")) && state.get("commitCount") == Some(&json!(2))));
    drop(window.run("git.select-commit", &[("commit", &parent)]));
    drop(window.wait_history(|state| state.get("selectedCommit") == Some(&json!(parent))));

    // Act: off, Enter moves to the history's first commit without checking the branch out.
    window.press("enter");
    let off = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(feature)));
    let branch_off = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    window.git.shell.context.update(|app| {
        SettingsRegistry::set(app, &rustide_git::CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER, true);
    });
    window.click_at("git-branches-row-2");
    window.press("enter");
    let on = window.wait_history(|state| state.get("title").and_then(Value::as_str).is_some_and(|title| title.ends_with("(feature/cart-total)")));

    // Assert
    assert_eq!(off.get("selectedCommit"), Some(&json!(feature)), "Enter moves to the first commit: {off}");
    assert_eq!(branch_off.trim(), "main", "off, Enter checks nothing out");
    assert_eq!(window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default().trim(), "feature/cart-total", "on, Enter checks out: {on}");
}

/// Covers GITBRANCH-033: checking out a branch while commits that belong to no branch are checked out asks first, names how many would be lost and offers
/// New Branch.
#[test]
fn checkout_branch_when_commits_on_no_branch_would_be_lost_should_ask_about_them() {
    // Arrange
    let repo = example_repository();
    repo.git(["checkout", "--quiet", "--detach", "HEAD"]).expect("a commit is checked out instead of a branch");
    repo.commit_file("detached.txt", "detached\n").expect("a commit is made on no branch");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.wait_state("git.branches", |state| {
        state.get("isReading") == Some(&json!(false)) && state.get("branchCount").and_then(Value::as_u64).is_some_and(|count| count > 0)
    });

    // Act
    let outcome = window.run("git.checkout-branch", &[("branch", "main")]);
    let asked = if matches!(outcome, CommandOutcome::Asked { .. }) { wait_question_any(&mut window) } else { Value::Null };

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "leaving commits on no branch asks first: {outcome:?}");
    let question = asked.get("question").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    assert!((question.contains('1') || question.contains("one")) && question.contains("commit"), "the question names how many commits would be lost: {asked}");
    let labels: Vec<String> = asked
        .get("answers")
        .and_then(Value::as_array)
        .map_or_default(|answers| answers.iter().filter_map(|answer| answer.get("label").and_then(Value::as_str).map(str::to_owned)).collect());
    assert!(labels.iter().any(|label| label.contains("New Branch")), "the question offers New Branch: {labels:?}");
}

/// Covers GITBASE-063 and GITHISTORY-061: when the branch moves before the reset question is answered, nothing is reset and the question comes again with
/// the new number of commits.
#[test]
fn reset_branch_when_the_branch_moved_before_the_answer_should_ask_again_and_change_nothing() {
    // Arrange
    let repo = example_repository();
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    let first = window.wait_question("git.reset-keep-changes");
    assert!(first.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("taking 2 commits off")), "{first}");
    window.repo.commit_file("src/Late.cs", "late\n").expect("the branch moves on");
    let moved_head = window.repo.git(["rev-parse", "HEAD"]).expect("the new head");

    // Act
    drop(window.run("git.refresh", &[]));
    window.settle();
    drop(window.answer("reset"));
    window.settle();
    let head_after = window.repo.git(["rev-parse", "HEAD"]).ok();

    // Assert
    assert_eq!(head_after.as_deref(), Some(moved_head.as_str()), "the branch must not be moved under the question asked before it changed");
    let again = window.wait_question("git.reset-keep-changes");
    assert!(
        again.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("taking 3 commits off")),
        "the question comes again with the new number: {again}"
    );
}

/// Covers GITHISTORY-061: a second reset question, after the branch moved, names the present number of commits taken off and not the number read first.
#[test]
fn reset_branch_when_asked_again_after_a_new_commit_should_name_the_new_count() {
    // Arrange
    let repo = example_repository();
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    let first = window.wait_question("git.reset-keep-changes");
    assert!(first.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("taking 2 commits off")), "{first}");
    drop(window.answer("cancel"));
    window.settle();
    window.repo.commit_file("src/Late.cs", "late\n").expect("the branch moves on");

    // Act
    drop(window.run("git.refresh", &[]));
    window.settle();
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    let second = window.wait_question("git.reset-keep-changes");

    // Assert
    assert!(
        second.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("taking 3 commits off")),
        "the question counts the commits taken off now: {second}"
    );
}

/// Covers GITHISTORY-061: when some commits taken off the branch are already on the server, the question says so even while the branch has other commits
/// that the server does not have.
#[test]
fn reset_branch_question_when_some_commits_taken_off_are_on_the_server_should_say_so() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.commit_file("src/Local.cs", "local\n").expect("a local commit the server does not have");
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("a commit on the server that leaves one more on the server behind");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    let question = window.wait_question("git.reset-keep-changes");

    // Assert
    let text = question.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("already on the server"), "the commits taken off include one the server has: {question}");
    drop(window.answer("cancel"));
}

/// Covers GITHISTORY-062 and GITBRANCH-062: when some squashed commits are already on the server, the question warns that they are replaced and that a push
/// then needs force.
#[test]
fn squash_commits_question_when_some_commits_are_on_the_server_should_warn_about_force() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.commit_file("src/Order.cs", "changed locally\n").expect("a local commit the server does not have");
    let newest = repo.git(["rev-parse", "HEAD"]).expect("the newest commit");
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("a commit that is also on the server");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.squash-commits", &[("commits", &format!("{older},{newest}")), ("message", "combined")]));
    let question = window.wait_question("git.squash-commits");

    // Assert
    let text = question.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("already on the server") && text.contains("force"), "{question}");
    drop(window.answer("cancel"));
}

/// Covers GITBRANCH-040, GITHISTORY-013, GITHISTORY-014 and GITHISTORY-060: New Branch opened with a branch to start from chooses that branch in Based on.
#[test]
fn new_branch_when_a_base_is_given_should_open_the_dialog_with_it_chosen() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");

    // Act
    let outcome = window.run("git.new-branch", &[("based-on", "feature/cart-total")]);
    window.git.window.run_until_parked();
    let dialog = window.git.state("git.branch-dialog");
    if !dialog.is_null() {
        drop(window.run("git.cancel-branch-dialog", &[]));
    }

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(dialog.get("kind"), Some(&json!("new")), "{dialog}");
    assert_eq!(dialog.get("basedOn"), Some(&json!("feature/cart-total")), "the dialog starts at the branch the menu was opened on: {dialog}");
}

/// Covers GITHISTORY-013: the context menu of a branch of the server has no Unset Upstream Branch and no Rename, and Pull, Push and Sync are disabled;
/// the folder of the server's branches offers only Fetch.
#[test]
fn branch_context_menu_when_the_branch_is_on_the_server_should_disable_the_local_and_server_rows_it_cannot_use() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.git(["push", "--quiet", "origin", "feature/cart-total"]).expect("the feature branch is pushed");
    repo.git(["fetch", "--quiet", "origin"]).expect("the server branch is known");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.toggle-branch-folder", &[("folder", "remotes/origin")]));
    let state = window.state();
    let rows = state.get("treeRows").and_then(Value::as_array).cloned().unwrap_or_default();
    let index_of = |key: &str| rows.iter().position(|row| row.get("key") == Some(&json!(key)));
    let remote_index = index_of("remote:origin/main").expect("the branch of the server is shown");
    let folder_index = index_of("folder:remotes/origin").expect("the folder of the server's branches is shown");

    // Act
    window.right_click(Box::leak(format!("git-branches-row-{remote_index}").into_boxed_str()));
    let remote_menu = window.context_menu();
    window.press("escape");
    window.right_click(Box::leak(format!("git-branches-row-{folder_index}").into_boxed_str()));
    let folder_menu = window.context_menu();
    window.press("escape");

    // Assert
    for absent in ["Unset Upstream Branch", "Rename"] {
        assert!(!remote_menu.iter().any(|row| row.get("label") == Some(&json!(absent))), "a branch of the server has no {absent}: {remote_menu:?}");
    }
    assert_eq!(row_of(&remote_menu, "git.fetch").get("isEnabled"), Some(&json!(true)), "{remote_menu:?}");
    for command in ["git.pull", "git.push", "git.sync"] {
        assert_eq!(row_of(&remote_menu, command).get("isEnabled"), Some(&json!(false)), "{command}: {remote_menu:?}");
    }
    assert_eq!(row_of(&remote_menu, "git.checkout-branch").get("isEnabled"), Some(&json!(true)), "{remote_menu:?}");
    assert_eq!(row_of(&remote_menu, "git.delete-branch").get("isEnabled"), Some(&json!(true)), "{remote_menu:?}");
    let folder_commands: Vec<&str> = folder_menu.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(folder_commands, ["git.fetch"], "only Fetch works on a folder of the server's branches: {folder_menu:?}");
}

/// Covers GITHISTORY-064: deleting a tag asks first, removes the local tag and leaves the tag on the server.
#[test]
fn delete_tag_when_the_tag_is_on_the_server_should_remove_only_the_local_one() {
    // Arrange
    let repo = example_repository();
    let remote = add_origin(&repo);
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    repo.git(["tag", "v1", &head]).expect("a tag");
    repo.git(["push", "--quiet", "origin", "refs/tags/v1"]).expect("the tag is on the server");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.delete-tag", &[("tag", "v1")]));
    let question = window.wait_question("git.delete-tag");
    drop(window.answer("delete"));
    window.settle();
    let local = window.repo.git(["tag", "--list", "v1"]).unwrap_or_default();
    let on_server = window.repo.git_in(&remote, ["rev-parse", "refs/tags/v1"], b"").ok();

    // Assert
    assert!(question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("v1")), "{question}");
    assert_eq!(local, "", "the local tag is gone");
    assert_eq!(on_server.as_deref(), Some(head.as_str()), "the tag on the server stays");
}

/// Covers GITHISTORY-013 and GITHISTORY-015: a branch of the server can be added to the history and shows in the single band.
#[test]
fn toggle_branch_in_history_when_the_branch_is_on_the_server_should_add_its_commits() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    repo.git(["push", "--quiet", "origin", "feature/cart-total"]).expect("the feature branch is pushed");
    repo.git(["fetch", "--quiet", "origin"]).expect("the server branch is known");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.toggle-branch-in-history", &[("branch", "origin/feature/cart-total")]);
    let toggled = if matches!(outcome, CommandOutcome::Completed) {
        window.wait_history(|state| state.get("toggledBranches") == Some(&json!(["origin/feature/cart-total"])))
    } else {
        Value::Null
    };

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "a branch of the server can be shown too: {outcome:?}");
    assert_eq!(toggled.pointer("/bands/isSingleBand"), Some(&json!(true)), "{toggled}");
    assert_eq!(toggled.get("commitCount"), Some(&json!(4)), "the commits of main and of the server branch are shown: {toggled}");
}

/// Covers GITHISTORY-060: with two commits selected with Ctrl, the commit's context menu enables Compare Commits and Squash Commits.
#[test]
fn context_menu_when_two_commits_are_selected_with_ctrl_should_enable_compare_and_squash() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    drop(window.run("git.toggle-commit-selection", &[("commit", &parent)]));
    drop(window.run("git.toggle-commit-selection", &[("commit", &head)]));
    let selected = window.state();
    assert_eq!(selected.get("selectedCommits").and_then(Value::as_array).map(Vec::len), Some(2), "two commits are selected: {selected}");

    // Act
    window.right_click("git-history-row-2");
    let menu = window.context_menu();

    // Assert
    assert_eq!(row_of(&menu, "git.compare-commits").get("isEnabled"), Some(&json!(true)), "two commits can be compared: {menu:?}");
    assert_eq!(
        row_of(&menu, "git.show-squash-commits-dialog").get("isEnabled"),
        Some(&json!(true)),
        "the selected commits ending at the newest can be squashed: {menu:?}"
    );
    window.press("escape");
}

/// Covers GITHISTORY-050 and GITHISTORY-051: selecting another commit while its details are shown ends the editing of the previous commit's message.
#[test]
fn select_commit_when_the_details_are_editing_a_message_should_end_the_editing() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));
    drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));
    drop(window.run("git.edit-commit-message", &[("commit", &head)]));
    let editing = window.wait_until(|state| state.pointer("/details/isEditingMessage") == Some(&json!(true)));
    assert_eq!(editing.pointer("/details/commit"), Some(&json!(head)));

    // Act
    drop(window.run("git.select-commit", &[("commit", &parent)]));
    let other = window.wait_history(|state| state.pointer("/details/commit") == Some(&json!(parent)));

    // Assert
    assert_eq!(other.pointer("/details/isEditingMessage"), Some(&json!(false)), "the other commit's details are not editing a message: {other}");
}

/// Covers GITHISTORY-022: the results of Filter History are a plain list without the bands and the graph.
#[test]
fn filter_history_when_active_should_draw_a_plain_list_without_the_graph() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");

    // Act
    drop(window.run("git.set-history-filter", &[("text", "Order"), ("field", "message")]));
    drop(window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1))));
    let graph_drawn = window.is_drawn("git-history-row-0-graph");

    // Assert
    assert!(!graph_drawn, "the filtered list has no graph column");
}

/// Covers GITBASE-093 and GITCHANGES-083: a path argument that is not absolute is refused and no history filter is applied.
#[test]
fn view_file_history_when_the_path_is_relative_should_refuse_it() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    drop(window.settle());

    // Act
    let outcome = window.run("git.view-file-history", &[("path", "src/Order.cs")]);
    let state = window.state();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "a relative path is refused: {outcome:?}");
    assert_eq!(state.get("isFiltering"), Some(&json!(false)), "nothing is filtered: {state}");
}

/// Covers GITHISTORY-020: Show First Parent Only draws the merge without the merged lines, so the graph takes fewer lanes than with all parents.
#[test]
fn toggle_first_parent_when_a_merge_has_many_parents_should_narrow_the_graph() {
    // Arrange
    let mut window = RepositoryWindow::open(octopus_repository()).expect("the window opens");
    drop(window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(6))));
    let before = window.bounds("git-history-row-2-graph").size.width;

    // Act
    drop(window.run("git.toggle-first-parent", &[]));
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));
    let after = window.bounds("git-history-row-2-graph").size.width;

    // Assert
    assert_eq!(state.get("commitCount"), Some(&json!(3)), "only the merge, its first parent and the root are shown: {state}");
    assert!(after < before, "the merged lines are no longer drawn: before {before:?}, after {after:?}");
}

/// Covers GITHISTORY-060: the newest commit of the branch cannot be cherry-picked onto itself; the command refuses and leaves no cherry-pick in progress.
#[test]
fn cherry_pick_commit_when_the_commit_is_the_newest_should_be_refused() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.cherry-pick-commit", &[("commit", &head)]);
    let in_progress_at = window.repo.git(["rev-parse", "--git-path", "CHERRY_PICK_HEAD"]).unwrap_or_default();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "the newest commit cannot be cherry-picked onto itself: {outcome:?}");
    assert!(!window.repo.folder().join(in_progress_at.trim()).exists(), "no cherry-pick is left in progress");
}

/// Covers GITHISTORY-051: only the newest commit can have its message amended; the command does not ask the amend-on-server question for another commit.
#[test]
fn amend_commit_message_when_the_commit_is_not_the_newest_should_be_refused_before_asking() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("a commit before the newest");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.amend-commit-message", &[("commit", &older), ("message", "cannot")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "only the newest commit can be amended here: {outcome:?}");
}

/// Covers GITHISTORY-062: commits that do not follow each other cannot be squashed, and the command refuses before asking the squash question.
#[test]
fn squash_commits_when_the_commits_do_not_follow_each_other_should_be_refused_before_asking() {
    // Arrange
    let repo = example_repository();
    let newest = repo.git(["rev-parse", "HEAD"]).expect("the newest commit");
    let oldest = repo.git(["rev-parse", "HEAD~2"]).expect("the commit two steps back");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.squash-commits", &[("commits", &format!("{oldest},{newest}")), ("message", "not a chain")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "the commits must follow each other: {outcome:?}");
}

/// Covers GITBASE-084 and GITHISTORY-061: a reset that asks first returns the open question, not the number of an operation that never started.
#[test]
fn reset_branch_when_it_asks_should_return_the_question_and_no_operation_number() {
    // Arrange
    let repo = example_repository();
    let target = repo.git(["rev-parse", "HEAD~1"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]);
    let question = window.wait_question("git.reset-keep-changes");
    drop(window.answer("cancel"));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "the question is open and no operation has started: {outcome:?} ({question})");
}

/// Covers GITHISTORY-061: a reset asked for with a commit that does not exist is refused before a question opens.
#[test]
fn reset_branch_when_the_commit_does_not_exist_should_be_refused_before_asking() {
    // Arrange
    let repo = example_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.reset-branch", &[("commit", "0123456789abcdef0123456789abcdef01234567"), ("mode", "keep-changes")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "a commit that does not exist cannot be reset to: {outcome:?}");
}

/// Covers GITHISTORY-061: a reset asked for with a branch name names the commit that branch points at, not the first eight characters of the branch name.
#[test]
fn reset_branch_when_given_a_branch_name_should_name_its_commit_in_the_question() {
    // Arrange
    let repo = example_repository();
    let feature = repo.git(["rev-parse", "feature/cart-total"]).expect("the branch's commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.reset-branch", &[("commit", "feature/cart-total"), ("mode", "keep-changes")]));
    let question = window.wait_question("git.reset-keep-changes");

    // Assert
    let text = question.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("feature/cart-total") || text.contains(&short_of(&feature)), "the question names the commit: {question}");
    drop(window.answer("cancel"));
}

/// Covers GITHISTORY-063: after a squash the message bar offers Undo, and Undo moves the branch back to the commit before the squashed ones.
#[test]
fn squash_commits_when_succeeded_should_offer_undo_that_moves_the_branch_back() {
    // Arrange
    let repo = example_repository();
    let old_head = repo.git(["rev-parse", "HEAD"]).expect("the head before the squash");
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("the commit before the newest");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    drop(window.run("git.squash-commits", &[("commits", &format!("{older},{old_head}")), ("message", "squashed")]));
    drop(window.wait_question("git.squash-commits"));
    drop(window.answer("squash"));
    let squashed = window.wait_history(|state| state.get("commitCount") == Some(&json!(2)));
    let bar = window.repository_message();
    let undo_drawn = window.is_drawn("git-history-message-bar-action");
    let clicked = window.click("git-history-message-bar-action");
    let undone = window.wait_history(|state| {
        state.get("commitCount") == Some(&json!(3))
            && state.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("id")) == Some(&json!(old_head))
    });

    // Assert
    assert_eq!(squashed.get("commitCount"), Some(&json!(2)), "{squashed}");
    assert_eq!(bar.get("action").and_then(|action| action.get("label")), Some(&json!("Undo")), "{bar}");
    assert_eq!(bar.get("action").and_then(|action| action.get("command")), Some(&json!("git.undo-branch-change")), "{bar}");
    assert!(undo_drawn, "the bar offers Undo");
    assert!(clicked, "Undo is clickable");
    assert_eq!(undone.get("commitCount"), Some(&json!(3)), "Undo brings the squashed commits back: {undone}");
    assert_eq!(window.repo.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(old_head.as_str()));
}

/// Covers GITCHANGES-083 and GITLINK-025: View History of a folder shows only the commits that changed files in it.
#[test]
fn view_file_history_when_the_path_is_a_folder_should_filter_the_history_to_it() {
    // Arrange
    let repo = example_repository();
    let folder = repo.path("src").to_string_lossy().into_owned();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.view-file-history", &[("path", &folder)]);
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(2)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(filtered.get("filter").and_then(|filter| filter.get("field")), Some(&json!("file")), "{filtered}");
    let messages: Vec<String> = filtered
        .get("commits")
        .and_then(Value::as_array)
        .map_or_default(|commits| commits.iter().filter_map(|commit| commit.get("message").and_then(Value::as_str).map(str::to_owned)).collect());
    assert!(messages.iter().all(|message| message == "src/Cart.cs" || message == "src/Order.cs"), "{messages:?}");
}

/// Covers GITHISTORY-021: a click on the name of the branch at the top of the history selects its newest commit.
#[test]
fn history_when_a_name_link_is_clicked_should_select_the_newest_commit_of_the_branch() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.select-commit", &[("commit", &parent)]));
    drop(window.wait_history(|state| state.get("selectedCommit") == Some(&json!(parent))));

    // Act
    let clicked = window.click("git-history-name-0");
    let state = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(head)));

    // Assert
    assert!(clicked, "the branch name is a link");
    assert_eq!(state.get("selectedCommit"), Some(&json!(head)), "the link selects the newest commit: {state}");
}

/// Covers GITHISTORY-003: dragging the divider widens the branches part.
#[test]
fn divider_when_dragged_to_the_right_should_widen_the_branches_part() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    let before = window.bounds("git-branches-pane").size.width;
    let start = window.bounds("git-branches-divider").center();
    let target = point(start.x + px(60.0), start.y);

    // Act
    window.git.window.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: start,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    window.git.window.run_until_parked();
    window.git.window.simulate_mouse_move(target, Some(MouseButton::Left), Modifiers::none());
    window.git.window.run_until_parked();
    let width = window.state().get("leftWidth").and_then(Value::as_f64).unwrap_or_default();
    let after = window.bounds("git-branches-pane").size.width;
    window.git.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position: target, modifiers: Modifiers::none(), click_count: 1 });
    window.git.window.run_until_parked();

    // Assert
    assert!(width > 290.0, "the divider drag widens the branches part: {width}");
    assert!(after > before, "the drawn pane is wider: before {before:?}, after {after:?}");
}

/// Covers GITHISTORY-050: the commit details show the tag line of a tagged commit, and the committer line only when the committer differs from the author.
#[test]
fn commit_details_when_the_commit_has_a_tag_and_one_person_should_show_the_tag_and_hide_the_committer() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    repo.git(["tag", "v1", &head]).expect("a tag at the newest commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &head)]));
    drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));
    let tag_drawn = window.is_drawn("git-details-tag-v1");
    let committer_drawn = window.is_drawn("git-details-committer");

    // Assert
    assert!(tag_drawn, "the Tag line shows the tag's label");
    assert!(!committer_drawn, "the committer is the author, so no committer line is shown");
}

/// Covers GITHISTORY-015, GITHISTORY-031 and GITBASE-011: deleting a branch that was added to the history takes it out again, and the history of the
/// remaining branch is shown without an error.
#[test]
fn history_when_a_toggled_branch_is_deleted_should_drop_it_and_keep_showing_the_others() {
    // Arrange
    let repo = example_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.wait_state("git.branches", |state| {
        state.get("isReading") == Some(&json!(false)) && state.get("branchCount").and_then(Value::as_u64).is_some_and(|count| count >= 2)
    });
    drop(window.run("git.toggle-branch-in-history", &[("branch", "feature/cart-total")]));
    drop(window.wait_history(|state| state.get("commitCount") == Some(&json!(4)) && state.get("isLoading") == Some(&json!(false))));

    // Act
    drop(window.run("git.delete-branch", &[("branch", "feature/cart-total")]));
    drop(window.wait_question("git.delete-branch"));
    drop(window.answer("delete"));
    window.settle();
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert_eq!(state.get("error"), Some(&Value::Null), "the deleted branch must not break the history: {state}");
    assert_eq!(state.get("commitCount"), Some(&json!(3)), "the history of main is shown again: {state}");
    assert_eq!(state.get("toggledBranches"), Some(&json!([])), "the deleted branch is no longer toggled: {state}");
}

/// Covers GITHISTORY-061 and GITBASE-060: a new file that Git does not know yet is not deleted by deleting changes, so the question does not count it as a
/// changed file that will be lost.
#[test]
fn reset_branch_question_when_only_a_new_file_exists_should_not_count_it_as_lost() {
    // Arrange
    let repo = example_repository();
    let target = repo.git(["rev-parse", "HEAD~1"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    window.repo.write("src/New.cs", "new\n").expect("a new file is written");
    drop(window.run("git.refresh", &[]));
    window.settle();

    // Act
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "delete-changes")]));
    let question = window.wait_question("git.reset-delete-changes");
    drop(window.answer("reset"));
    window.settle();
    let still_there = window.repo.path("src/New.cs").exists();

    // Assert
    let text = question.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(still_there, "git reset --hard leaves the new file where it is");
    assert!(!text.contains("will be lost"), "the new file is not lost, so the question must not say one is: {question}");
}

/// Covers GITHISTORY-063: Undo is offered only after a reset, squash or amend; without one the command refuses and moves no branch.
#[test]
fn undo_branch_change_when_no_operation_offers_undo_should_be_refused() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("an older commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    let outcome = window.run("git.undo-branch-change", &[("commit", &target)]);
    let head_after = window.repo.git(["rev-parse", "HEAD"]).ok();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "no branch change can be undone now: {outcome:?}");
    assert_eq!(head_after.as_deref(), Some(head.as_str()), "the branch stays where it is");
}

/// Covers GITHISTORY-063 and GITBASE-063: after the branch was switched outside Rustide, the Undo of an earlier reset does not move the other branch.
#[test]
fn undo_branch_change_when_another_branch_was_checked_out_should_not_move_it() {
    // Arrange
    let repo = example_repository();
    let old_head = repo.git(["rev-parse", "HEAD"]).expect("the head before the reset");
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    drop(window.wait_question("git.reset-keep-changes"));
    drop(window.answer("reset"));
    drop(window.wait_history(|state| state.get("commitCount") == Some(&json!(1)) && state.get("isLoading") == Some(&json!(false))));
    assert_eq!(window.repository_message().pointer("/action/label"), Some(&json!("Undo")), "the reset offers Undo");
    window.repo.git(["checkout", "--quiet", "-b", "other"]).expect("another branch is checked out outside Rustide");
    drop(window.run("git.refresh", &[]));
    window.settle();

    // Act
    let clicked = window.click("git-history-message-bar-action");
    window.settle();
    let other_after = window.repo.git(["rev-parse", "other"]).ok();

    // Assert
    assert!(clicked, "the Undo link is still on the bar");
    assert_eq!(other_after.as_deref(), Some(target.as_str()), "Undo must not move a branch that was not reset: old head {old_head}");
}

/// Covers THEMEDARK-175 to THEMEDARK-183: the theme carries the colors of the Git Repository window.
#[test]
fn dark_theme_when_called_should_carry_the_git_repository_window_colors() {
    // Arrange
    let theme = Theme::dark();
    let colors = &theme.colors;
    let cases: [(&str, ThemeColor, ThemeColor); 29] = [
        ("THEMEDARK-175 menu accent", colors.git_accent_on_menu, ThemeColor::rgb(0xEE, 0x38, 0x18)),
        ("THEMEDARK-175 tool window accent", colors.git_accent_on_tool_window, ThemeColor::rgb(0xE3, 0x31, 0x11)),
        ("THEMEDARK-176 divider", colors.git_history_divider, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-176 band", colors.git_history_band, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-176 heading line", colors.git_history_heading_line, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-176 heading text", colors.git_history_heading_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-176 band name", colors.git_history_band_name, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-176 tree text", colors.git_history_tree_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-176 tree dim text", colors.git_history_tree_dim_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-177 link", colors.link_text, ThemeColor::rgb(0x83, 0xBE, 0xEB)),
        ("THEMEDARK-177 link that cannot be used", colors.link_disabled_text, ThemeColor::rgb(0x80, 0x80, 0x80)),
        ("THEMEDARK-177 line between links", colors.git_history_link_separator, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-178 first graph line", colors.git_graph_first_line, ThemeColor::rgb(0x5C, 0xAA, 0xE5)),
        ("THEMEDARK-178 selected commit", colors.git_graph_selected, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-179 label text and glyph", colors.git_label_text, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-180 message", colors.git_history_message_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-180 meta", colors.git_history_meta_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-180 outgoing arrow", colors.git_history_outgoing_arrow, ThemeColor::rgb(0xE2, 0xE2, 0xE2)),
        ("THEMEDARK-180 selected row", colors.git_history_selected_fill, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-181 toolbar blue", colors.git_history_toolbar_blue, ThemeColor::rgb(0x51, 0xB4, 0xFF)),
        ("THEMEDARK-181 toolbar stroke", colors.git_history_toolbar_stroke, ThemeColor::rgb(0xE2, 0xE2, 0xE2)),
        ("THEMEDARK-181 toolbar dim stroke", colors.git_history_toolbar_dim_stroke, ThemeColor::rgb(0xB2, 0xB2, 0xB2)),
        ("THEMEDARK-181 toolbar disabled", colors.git_history_toolbar_disabled, ThemeColor::rgb(0x4E, 0x4E, 0x4E)),
        ("THEMEDARK-182 tab accent", colors.accent, ThemeColor::rgb(0x71, 0x60, 0xE8)),
        ("THEMEDARK-182 tab fill", colors.document_tab_uncolored_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-182 tab label", colors.document_tab_uncolored_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-183 filter fill", colors.git_filter_history_fill, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-183 filter border", colors.git_filter_history_border, ThemeColor::rgb(0x42, 0x42, 0x42)),
        ("THEMEDARK-183 filter text", colors.git_filter_history_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
    ];

    // Act
    let mut mismatches = Vec::new();
    for (case, actual, expected) in cases {
        if actual != expected {
            mismatches.push(format!("{case}: {actual:?} != {expected:?}"));
        }
    }

    // Assert
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// Covers GITHISTORY-032 and GITHISTORY-050: a commit message that holds the record separator character keeps its whole text.
#[test]
fn history_when_a_commit_message_holds_the_record_separator_should_keep_the_whole_message() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git_in(&repo.folder(), ["commit", "--allow-empty", "--quiet", "--file=-"], b"before\x1eafter\n").expect("a commit with a control character");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let state = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(1)));

    // Assert
    let message = state
        .get("commits")
        .and_then(Value::as_array)
        .and_then(|commits| commits.first())
        .and_then(|commit| commit.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert_eq!(message, "before\x1eafter", "the whole message is kept: {state}");
}

/// Covers GITHISTORY-022 and GITHISTORY-090: an earlier filter that looked in the author or a file is chosen again with the field it had.
#[test]
fn filter_history_when_an_earlier_author_filter_is_chosen_should_search_the_author_again() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    drop(window.run("git.set-history-filter", &[("text", "Ada"), ("field", "author")]));
    drop(window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(3))));
    drop(window.run("git.set-history-filter", &[("text", ""), ("field", "all")]));
    drop(window.wait_history(|state| state.get("isFiltering") == Some(&json!(false))));

    // Act
    window.click_at("git-filter-history-arrow");
    let row_clicked = window.click("menu-0-row-0");
    let state = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(row_clicked, "the earlier filter is shown and can be chosen");
    assert_eq!(state.pointer("/filter/field"), Some(&json!("author")), "the earlier filter keeps its field: {state}");
    assert_eq!(state.get("commitCount"), Some(&json!(3)), "the author filter finds all three commits: {state}");
}

/// Covers GITBASE-090 and GITCHANGES-083: View History names a file whose name is not valid text by its quoted form, and finds its commits.
#[test]
fn view_file_history_when_the_file_name_is_not_valid_text_should_use_the_quoted_form() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.add_to_index(&[("100644", 0, b"caf\xe9.txt")]).expect("the index holds the name that is not valid text");
    repo.git(["commit", "--quiet", "--message", "encoded"]).expect("the commit is made");
    let folder = repo.folder().to_string_lossy().replace('\\', "\\\\");
    let path = format!("\"{folder}/caf\\351.txt\"");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.view-file-history", &[("path", &path)]);
    let state = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(state.get("commitCount"), Some(&json!(1)), "the commit that changed the named file is shown: {state}");
}

/// Covers GITBASE-090, GITCHANGES-083 and GITHISTORY-022: View History of a file names that file exactly, so a bracket in its name is not a pattern that
/// matches another file.
#[test]
fn view_file_history_when_a_file_name_has_brackets_should_show_only_that_file() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.commit_file("a[1].txt", "one\n").expect("the first file is committed");
    repo.commit_file("a1.txt", "two\n").expect("a file the brackets would also match is committed");
    let file = repo.path("a[1].txt").to_string_lossy().into_owned();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.view-file-history", &[("path", &file)]);
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(filtered.get("commitCount"), Some(&json!(1)), "only the commit of the named file: {filtered}");
}

/// Covers GITCHANGES-083: View History without a path takes the selected changed file of the Git Changes window.
#[test]
fn view_file_history_when_the_path_is_left_out_should_use_the_selected_changed_file() {
    // Arrange
    let repo = example_repository();
    repo.write("src/Order.cs", "changed\n").expect("the file is changed");
    let mut window = RepositoryWindow::open_changes_only(repo).expect("the window opens");
    let changed = window.wait_state("git.changes", |state| {
        state.get("rows").and_then(Value::as_array).is_some_and(|rows| rows.iter().any(|row| row.get("path") == Some(&json!("src/Order.cs"))))
    });
    assert!(changed.get("rows").and_then(Value::as_array).is_some(), "the changed file is listed");
    let path = window.repo.path("src/Order.cs").to_string_lossy().into_owned();
    drop(window.run("git.select-change", &[("section", "changes"), ("path", &path)]));

    // Act
    let outcome = window.run("git.view-file-history", &[]);
    let state = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(state.pointer("/filter/field"), Some(&json!("file")), "{state}");
    assert_eq!(state.pointer("/filter/activeText"), Some(&json!("src/Order.cs")), "{state}");
}

/// Covers the edge case of specs/git/branches.md (a branch and a tag with the same name) and GITHISTORY-013: selecting that name means the branch.
#[test]
fn select_branch_when_a_tag_has_the_branches_name_should_select_the_branch() {
    // Arrange
    let repo = example_repository();
    repo.git(["tag", "main", "HEAD~1"]).expect("a tag with the branch's name");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.select-branch", &[("branch", "main")]);
    let state = window.wait_history(|state| state.get("selectedBranch") == Some(&json!("branch:main")) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(state.get("commitCount"), Some(&json!(3)), "the history of the branch, not of the tag: {state}");
}

/// Covers hostile inputs of GITHISTORY-060 to GITHISTORY-064: option-like commit, tag and branch values are refused and change nothing in the repository.
#[test]
fn operations_when_an_argument_starts_with_a_dash_should_fail_and_change_nothing() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let cases = [
        ("checkout commit", rustide_git::GitOperation::CheckoutCommit { commit: "--orphan".to_owned() }),
        ("revert commit", rustide_git::GitOperation::RevertCommit { commit: "--no-edit".to_owned() }),
        ("reset branch", rustide_git::GitOperation::ResetBranch { commit: "--hard".to_owned(), mode: rustide_git::ResetMode::KeepChanges }),
        ("cherry-pick commit", rustide_git::GitOperation::CherryPickCommit { commit: "--continue".to_owned() }),
        ("new tag name", rustide_git::GitOperation::NewTag { tag: "--annotate".to_owned(), commit: head.clone(), message: None }),
        ("new tag commit", rustide_git::GitOperation::NewTag { tag: "v1".to_owned(), commit: "--no-verify".to_owned(), message: None }),
        ("delete tag", rustide_git::GitOperation::DeleteTag { tag: "--all".to_owned() }),
        ("push tag", rustide_git::GitOperation::PushTag { tag: "--all".to_owned() }),
        ("unset upstream", rustide_git::GitOperation::UnsetUpstream { branch: "--all".to_owned() }),
        ("amend message commit", rustide_git::GitOperation::AmendMessage { commit: "--amend".to_owned(), message: "message".to_owned() }),
        ("undo branch change", rustide_git::GitOperation::UndoBranchChange { commit: "--keep".to_owned() }),
        ("squash commits", rustide_git::GitOperation::SquashCommits { commits: vec!["--quiet".to_owned(), head.clone()], message: "message".to_owned() }),
    ];

    for (case, operation) in cases {
        // Act
        let outcome = run(&repo, operation);

        // Assert
        assert!(matches!(outcome, Some(rustide_git::OperationOutcome::Failed { .. })), "case: {case}: {outcome:?}");
    }

    // Assert
    assert_eq!(repo.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(head.as_str()), "nothing moved the branch");
    assert_eq!(repo.git(["tag", "--list"]).unwrap_or_default(), "", "no tag was made");
}

/// Covers GITHISTORY-004 and GITHISTORY-017: the settings of the Git Repository window start off, so the window is not restored and Enter does not check
/// a branch out.
#[test]
fn git_settings_when_registered_should_start_with_the_window_not_restored_and_checkout_off() {
    // Arrange
    let window = RepositoryWindow::open(example_repository()).expect("the window opens");

    // Act
    let (restore, check_out) = window.git.shell.context.read(|app| {
        (
            SettingsRegistry::get(app, &rustide_git::RESTORE_GIT_REPOSITORY_WINDOW),
            SettingsRegistry::get(app, &rustide_git::CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER),
        )
    });

    // Assert
    assert!(!restore, "GITHISTORY-004: the window is not restored unless the user wants that");
    assert!(!check_out, "GITHISTORY-017: checkout by double click or Enter is off by default");
}

/// Covers GITHISTORY-091: the state `git.tags` lists the tags of the repository even while the Git Repository window has not been opened.
#[test]
fn tags_state_when_the_window_was_never_opened_should_still_list_the_tags() {
    // Arrange
    let repo = example_repository();
    repo.git(["tag", "v1", "HEAD"]).expect("a tag");
    let window = RepositoryWindow::open_changes_only(repo).expect("the window opens");

    // Act
    let tags = window.git.state("git.tags");

    // Assert
    assert_eq!(tags.get("tagCount"), Some(&json!(1)), "the tag of the repository is listed: {tags}");
    assert!(tags.get("tags").and_then(Value::as_array).is_some_and(|listed| listed.iter().any(|tag| tag.get("name") == Some(&json!("v1")))), "{tags}");
}
