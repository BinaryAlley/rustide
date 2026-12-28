//! Behavior tests for what is done to a branch or a tag whose name another one has too: a branch of this repository that is called like one of the server,
//! such as `origin/topic`, and a tag that is called like a branch (GITBRANCH-020, GITBRANCH-023, GITBRANCH-040, GITBRANCH-052, GITBRANCH-053,
//! GITBRANCH-060, GITBRANCH-061, GITBRANCH-070, GITHISTORY-013, GITHISTORY-014). Only the chosen one is taken, and only it changes.

use std::{collections::BTreeSet, io};

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER, GitOperation, fixtures::TestRepository};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    branches_support::{finish_branch_reading, load_branches},
    git_operations::run,
    remote_operations::add_bare_remote,
    repository_window::{RepositoryWindow, example_repository},
};

/// The name that both branches have.
pub(crate) const NAME: &str = "origin/topic";

/// The whole name of the branch of this repository.
pub(crate) const LOCAL: &str = "refs/heads/origin/topic";

/// The whole name of the branch of the server.
pub(crate) const REMOTE: &str = "refs/remotes/origin/topic";

/// The whole name of the tag that is called like both.
const TAG: &str = "refs/tags/origin/topic";

/// The rows of the branch tree of both branches, with the whole name of each.
const ROWS: [(&str, &str); 2] = [("remote:origin/topic", REMOTE), ("branch:origin/topic", LOCAL)];

/// Returns a repository on `main` whose server, a folder beside it, has the branch `topic` with a commit of its own, and that has a branch `origin/topic` with
/// another commit of its own.
///
/// # Errors
///
/// Returns why Git could not make it.
pub(crate) fn repository() -> io::Result<TestRepository> {
    let repository = example_repository();
    add_bare_remote(&repository, "origin")?;
    repository.git(["push", "--quiet", "origin", "feature/cart-total:refs/heads/topic"])?;
    repository.git(["branch", "--quiet", "--no-track", NAME, "main~1"])?;
    repository.git(["checkout", "--quiet", NAME])?;
    repository.commit_file("src/Own.cs", "own\n")?;
    repository.git(["checkout", "--quiet", "main"])?;
    Ok(repository)
}

/// Opens the window for [`repository`] with the branches of the server shown.
///
/// # Errors
///
/// Returns why the repository or the window could not be set up.
fn open() -> Result<RepositoryWindow, String> {
    open_repository(repository().map_err(|error| error.to_string())?)
}

/// Opens the window for `repository` with the branches of the server and the tags shown, and waits until the branches are read.
///
/// # Errors
///
/// Returns why the window could not be set up.
pub(crate) fn open_repository(repository: TestRepository) -> Result<RepositoryWindow, String> {
    let mut window = RepositoryWindow::open(repository)?;
    window.run("git.toggle-branch-folder", &[("folder", "remotes/origin")]);
    window.run("git.toggle-branch-folder", &[("folder", "tags")]);
    window.settle();
    load_branches(&mut window.git.shell);
    window.run("git.close-branch-picker", &[]);
    Ok(window)
}

/// Returns the id of the commit at `name`, or an empty text when there is none.
pub(crate) fn at(window: &RepositoryWindow, name: &str) -> String {
    window.repo.git(["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).unwrap_or_default()
}

/// Returns the branches and tags of the server with their commits.
pub(crate) fn on_server(window: &RepositoryWindow) -> String {
    window.repo.git(["ls-remote", "origin"]).unwrap_or_default()
}

/// Opens the menu of the row `key` of the branch tree and chooses the row of `command` there. Returns whether both are drawn.
fn choose(window: &mut RepositoryWindow, key: &str, command: &str) -> bool {
    let rows = window.state().get("treeRows").and_then(Value::as_array).cloned().unwrap_or_default();
    let Some(row) = rows.iter().position(|row| row["key"] == json!(key)) else { return false };
    window.right_click(format!("git-branches-row-{row}").leak());
    let Some(index) = window.context_menu().iter().position(|entry| entry["command"] == json!(command)) else { return false };
    let is_drawn = window.click(format!("menu-0-row-{index}").leak());
    finish_branch_reading(&mut window.git.shell);
    window.settle();
    is_drawn
}

/// Answers the question that is open with `answer`, waits until what follows is done, and returns the text of the question.
fn confirm(window: &mut RepositoryWindow, answer: &str) -> String {
    let asked = window.question();
    window.answer(answer);
    window.settle();
    asked.get("question").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Presses Create in the New Branch dialog and waits until the branch is made. Returns whether the button is drawn.
fn press_create(window: &mut RepositoryWindow) -> bool {
    press_in_dialog(window, "git-branch-create")
}

/// Presses the button with the debug selector `selector` in the dialog that is open and waits until what follows is done. Returns whether it is drawn.
fn press_in_dialog(window: &mut RepositoryWindow, selector: &'static str) -> bool {
    let main = window.git.window.update(|main_window, _| main_window.window_handle());
    let Some(handle) = window.git.shell.context.windows().into_iter().find(|handle| *handle != main) else { return false };
    let mut dialog = VisualTestContext::from_window(handle, &window.git.shell.context);
    dialog.run_until_parked();
    let Some(bounds) = dialog.debug_bounds(selector) else { return false };
    dialog.simulate_click(bounds.center(), Modifiers::none());
    dialog.run_until_parked();
    window.settle();
    true
}

/// Covers GITBRANCH-052, GITBRANCH-053 and GITHISTORY-013: Delete deletes the branch of its row, on the server or here, and the other one stays.
#[test]
fn delete_branch_when_another_branch_has_the_same_name_should_delete_only_the_chosen_one() {
    for (key, whole) in ROWS {
        // Arrange
        let mut window = open().expect("the window opens");
        let (local, remote) = (at(&window, LOCAL), at(&window, REMOTE));

        // Act
        let is_drawn = choose(&mut window, key, "git.delete-branch");
        let asked = confirm(&mut window, "delete");

        // Assert
        let is_remote = whole == REMOTE;
        assert!(is_drawn, "{key}: the row is drawn");
        assert!(!asked.contains("refs/"), "{key}: the question names the branch as it is shown: {asked}");
        assert_eq!(at(&window, LOCAL), if is_remote { local } else { String::new() }, "{key}: the local branch: {asked}");
        assert_eq!(on_server(&window).contains("refs/heads/topic"), !is_remote, "{key}: the branch on the server: {asked}");
        assert_eq!(at(&window, REMOTE), if is_remote { String::new() } else { remote }, "{key}: what was last seen of the server: {asked}");
    }
}

/// Covers GITBRANCH-053: a tag of the server that is called like the branch does not stand in the way of deleting the branch, and stays.
#[test]
fn delete_branch_when_the_server_has_a_tag_with_the_same_name_should_delete_the_branch_there() {
    // Arrange
    let repository = repository().expect("git works");
    repository.git(["push", "--quiet", "origin", "main:refs/tags/topic"]).expect("git works");
    let mut window = open_repository(repository).expect("the window opens");

    // Act
    window.run("git.delete-branch", &[("branch", REMOTE)]);
    confirm(&mut window, "delete");

    // Assert
    let left = on_server(&window);
    assert!(!left.contains("refs/heads/topic") && left.contains("refs/tags/topic"), "{left}: {}", window.repository_message());
}

/// Covers GITBASE-087 and GITBRANCH-070: an agent that names the branch of the server needs Push to delete it, and a short name, which stands for the branch
/// of this repository, needs Commit.
#[test]
fn delete_branch_when_an_agent_names_the_branch_should_need_the_permission_for_that_one() {
    for (name, permission, other) in [(REMOTE, "Push", "Commit"), (LOCAL, "Commit", "Push"), (NAME, "Commit", "Push")] {
        for (granted, is_asked) in [(permission, true), (other, false)] {
            // Arrange
            let window = open().expect("the window opens");
            window.git.shell.switch_on(&[granted]);
            let arguments = CommandArguments::default().with("branch", name);

            // Act
            let outcome = window.git.shell.context.update(|app| {
                let permissions: BTreeSet<&'static str> = [granted].into_iter().collect();
                CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, |agent_app| {
                    CommandDispatcher::run(CommandId::new("git.delete-branch"), &arguments, agent_app)
                })
            });

            // Assert
            assert_eq!(matches!(outcome, CommandOutcome::Asked { .. }), is_asked, "{name} with {granted}: {outcome:?}");
        }
    }
}

/// Covers GITBRANCH-020, GITBRANCH-023 and GITHISTORY-013: Checkout of the server's branch makes a branch that follows it, and Checkout of the local one
/// switches to that.
#[test]
fn checkout_branch_when_another_branch_has_the_same_name_should_check_out_the_chosen_one() {
    for ((key, whole), (current, follows)) in ROWS.into_iter().zip([("refs/heads/topic", REMOTE), (LOCAL, "")]) {
        // Arrange
        let mut window = open().expect("the window opens");
        let (expected, local) = (at(&window, whole), at(&window, LOCAL));

        // Act
        let is_drawn = choose(&mut window, key, "git.checkout-branch");

        // Assert
        let head = window.repo.git(["symbolic-ref", "HEAD"]).unwrap_or_default();
        let upstream = window.repo.git(["for-each-ref", "--format=%(upstream)", current]).unwrap_or_default();
        assert!(is_drawn, "{key}: the row is drawn");
        assert_eq!((head.as_str(), at(&window, "HEAD"), upstream.as_str()), (current, expected, follows), "{key}");
        assert_eq!(at(&window, LOCAL), local, "{key}: the local branch stays where it was");
    }
}

/// Covers GITBRANCH-033 and GITHISTORY-013: Checkout Tip Commit checks out the commit of the chosen branch, also when a tag has the name.
#[test]
fn checkout_commit_when_another_branch_and_a_tag_have_the_same_name_should_check_out_the_commit_of_the_chosen_one() {
    for (key, whole) in ROWS {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, whole);

        // Act
        let is_drawn = choose(&mut window, key, "git.checkout-commit");
        let asked = confirm(&mut window, "checkout");

        // Assert
        assert!(is_drawn, "{key}: the row is drawn");
        assert!(!asked.contains("refs/"), "{key}: {asked}");
        assert_eq!(at(&window, "HEAD"), expected, "{key}: {asked}");
        assert!(window.repo.git(["symbolic-ref", "--quiet", "HEAD"]).is_err(), "{key}: no branch is checked out");
    }
}

/// Covers GITBRANCH-060 and GITHISTORY-013: Merge merges the chosen branch, and the question and the message of the commit name it as it is shown.
#[test]
fn merge_branch_when_another_branch_has_the_same_name_should_merge_the_chosen_one() {
    for ((key, whole), subject) in ROWS.into_iter().zip(["Merge remote-tracking branch 'origin/topic'", "Merge branch 'origin/topic'"]) {
        // Arrange
        let mut window = open().expect("the window opens");
        let expected = at(&window, whole);

        // Act
        let is_drawn = choose(&mut window, key, "git.merge-branch");
        let asked = confirm(&mut window, "merge");

        // Assert
        assert!(is_drawn, "{key}: the row is drawn");
        assert_eq!(asked, "Merge 'origin/topic' into 'main'.", "{key}");
        assert_eq!(at(&window, "HEAD^2"), expected, "{key}: {}", window.repository_message());
        assert_eq!(window.repo.git(["log", "-1", "--format=%s"]).unwrap_or_default(), subject, "{key}");
    }
}

/// Covers GITBRANCH-073: the message of a merge into another branch than `main` is the one of Git, which names both, and the merged one as it is shown.
#[test]
fn merge_when_the_name_is_whole_should_write_the_message_of_git_with_the_shown_names() {
    // Arrange
    let repository = repository().expect("git works");
    repository.git(["checkout", "--quiet", "-b", "work"]).expect("git works");

    // Act
    let outcome = run(&repository, GitOperation::Merge { branch: REMOTE.to_owned(), is_commit_made: true });

    // Assert
    let message = repository.git(["log", "-1", "--format=%B"]).unwrap_or_default();
    assert_eq!(message.trim(), "Merge remote-tracking branch 'origin/topic' into work", "{outcome:?}");
}

/// Covers GITBRANCH-061 and GITHISTORY-013: Rebase puts the current branch on top of the chosen one, and the question names it as it is shown.
#[test]
fn rebase_onto_branch_when_another_branch_has_the_same_name_should_rebase_onto_the_chosen_one() {
    for (key, whole) in ROWS {
        // Arrange
        let mut window = open().expect("the window opens");
        let expected = at(&window, whole);

        // Act
        let is_drawn = choose(&mut window, key, "git.rebase-onto-branch");
        let asked = confirm(&mut window, "rebase");

        // Assert
        assert!(is_drawn, "{key}: the row is drawn");
        assert!(asked.starts_with("Rebase 'main' onto 'origin/topic'."), "{key}: {asked}");
        assert_eq!(at(&window, "main~1"), expected, "{key}: {}", window.repository_message());
    }
}

/// Covers GITBRANCH-063 and GITBRANCH-022: the changes in the way of a rebase are put aside and the rebase goes onto the chosen branch, which the question
/// and the stash name as it is shown.
#[test]
fn rebase_onto_branch_when_changes_are_in_the_way_should_stash_them_and_take_the_chosen_one() {
    // Arrange
    let mut window = open().expect("the window opens");
    let expected = at(&window, REMOTE);
    window.repo.write("Readme.md", "changed\n").expect("the file is written");
    window.git.shell.refresh();
    window.settle();

    // Act
    window.run("git.rebase-onto-branch", &[("branch", REMOTE)]);
    confirm(&mut window, "rebase");
    let in_the_way = window.wait_question("git.rebase-with-changes");
    confirm(&mut window, "stash-leave");

    // Assert
    let stash = window.repo.git(["stash", "list"]).unwrap_or_default();
    assert!(!in_the_way.to_string().contains("refs/"), "{in_the_way}");
    assert_eq!(at(&window, "main~1"), expected, "{}", window.repository_message());
    assert!(stash.contains("Changes before rebasing onto origin/topic"), "{stash}");
}

/// Covers GITHISTORY-061 and GITHISTORY-013: Reset moves the current branch to the chosen one.
#[test]
fn reset_branch_when_another_branch_and_a_tag_have_the_same_name_should_move_to_the_chosen_one() {
    for (key, whole) in ROWS {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, whole);
        let rows = window.state()["treeRows"].as_array().cloned().unwrap_or_default();
        let row = rows.iter().position(|row| row["key"] == json!(key)).expect("the branch is shown");
        window.right_click(format!("git-branches-row-{row}").leak());
        let reset = window.context_menu().iter().position(|entry| entry["label"] == json!("Reset")).expect("the menu has Reset");
        window.click(format!("menu-0-row-{reset}").leak());

        // Act
        let is_drawn = window.click("menu-1-row-1");
        window.wait_question("git.reset-delete-changes");
        confirm(&mut window, "reset");

        // Assert
        assert!(is_drawn, "{key}: the row is drawn");
        assert_eq!(at(&window, "main"), expected, "{key}: {}", window.repository_message());
    }
}

/// Covers GITHISTORY-013 and GITHISTORY-060: Cherry-Pick copies the newest commit of the chosen branch.
#[test]
fn cherry_pick_commit_when_another_branch_and_a_tag_have_the_same_name_should_copy_from_the_chosen_one() {
    for ((key, _), subject) in ROWS.into_iter().zip(["src/Cart.cs", "src/Own.cs"]) {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let before = at(&window, "main");

        // Act
        let is_drawn = choose(&mut window, key, "git.cherry-pick-commit");
        confirm(&mut window, "cherry-pick");

        // Assert
        assert!(is_drawn, "{key}: the row is drawn");
        assert_eq!(at(&window, "main~1"), before, "{key}: {}", window.repository_message());
        assert_eq!(window.repo.git(["log", "-1", "--format=%s"]).unwrap_or_default(), subject, "{key}");
    }
}

/// Covers GITBRANCH-040, GITHISTORY-013 and GITHISTORY-014: a new branch from a row begins at the commit of that row, whichever of the branches and the tag it
/// is, and the dialog names it as it is shown.
#[test]
fn new_branch_when_several_have_the_same_name_should_begin_at_the_chosen_one() {
    for (key, whole) in ROWS.into_iter().chain([("tag:origin/topic", TAG)]) {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, whole);

        // Act
        let is_drawn = choose(&mut window, key, "git.new-branch");
        let dialog = window.git.state("git.branch-dialog");
        window.run("git.set-branch-dialog-name", &[("name", "made")]);
        let is_pressed = press_create(&mut window);

        // Assert
        assert!(is_drawn && is_pressed, "{key}: the row and the button are drawn");
        assert_eq!((&dialog["basedOn"], &dialog["isBaseRemote"]), (&json!(NAME), &json!(whole == REMOTE)), "{key}: {dialog}");
        assert_eq!(at(&window, "refs/heads/made"), expected, "{key}: {}", window.git.state("git.branch-dialog"));
    }
}

/// Covers GITHISTORY-014: the current branch is rebased onto the commit of the tag of the row, whether or not a branch has the tag's name.
#[test]
fn rebase_onto_tag_when_a_branch_has_or_has_not_the_same_name_should_rebase_onto_the_tag() {
    for name in [NAME, "v1"] {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", &format!("refs/tags/{name}"), "feature/cart-total"]).expect("git works");
        repository.git(["push", "--quiet", "--force", "origin", "main~2:refs/heads/topic"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, "feature/cart-total");

        // Act
        let is_drawn = choose(&mut window, &format!("tag:{name}"), "git.rebase-onto-branch");
        let asked = confirm(&mut window, "rebase");

        // Assert
        assert!(is_drawn, "{name}: the row is drawn");
        assert!(asked.starts_with(&format!("Rebase 'main' onto '{name}'.")), "{name}: {asked}");
        assert_eq!(at(&window, "main~1"), expected, "{name}: {}", window.repository_message());
    }
}

/// Covers GITHISTORY-014: Delete of a tag deletes the tag, and the branches with its name stay.
#[test]
fn delete_tag_when_branches_have_the_same_name_should_delete_only_the_tag() {
    // Arrange
    let repository = repository().expect("git works");
    repository.git(["update-ref", TAG, "main~2"]).expect("git works");
    let mut window = open_repository(repository).expect("the window opens");
    let before = (at(&window, LOCAL), at(&window, REMOTE));

    // Act
    let is_drawn = choose(&mut window, "tag:origin/topic", "git.delete-tag");
    confirm(&mut window, "delete");

    // Assert
    assert!(is_drawn, "the row is drawn");
    assert_eq!((at(&window, LOCAL), at(&window, REMOTE)), before);
    assert_eq!(at(&window, TAG), "");
    assert!(on_server(&window).contains("refs/heads/topic"));
}

/// Covers GITBRANCH-011 and GITBRANCH-070: the menu of the branch picker names the branch of its row, so that Delete and Merge of the server's branch are not
/// done to the local one.
#[test]
fn branch_picker_when_a_local_branch_has_the_same_name_should_act_on_the_branch_of_the_row() {
    for (command, answer) in [("git.delete-branch", "delete"), ("git.merge-branch", "merge")] {
        // Arrange
        let mut window = open().expect("the window opens");
        let (local, remote) = (at(&window, LOCAL), at(&window, REMOTE));
        load_branches(&mut window.git.shell);
        window.run("git.select-branch-tab", &[("tab", "remotes")]);
        window.run("git.set-branch-filter", &[("text", "topic")]);
        window.git.window.run_until_parked();
        window.right_click("git-branch-picker-row-0");
        let menu = window.branches()["contextMenu"].as_array().cloned().unwrap_or_default();
        let index = menu.iter().position(|entry| entry["command"] == json!(command)).expect("the menu has the row");

        // Act
        let is_drawn = window.click(format!("menu-0-row-{index}").leak());
        confirm(&mut window, answer);

        // Assert
        assert!(is_drawn, "{command}: the row is drawn");
        assert_eq!(at(&window, LOCAL), local, "{command}: the local branch stays");
        if answer == "delete" {
            assert!(!on_server(&window).contains("refs/heads/topic"), "the branch of the server is gone");
        } else {
            assert_eq!(at(&window, "HEAD^2"), remote, "{}", window.repository_message());
        }
    }
}

/// Covers GITBRANCH-023: a click on a branch of the server in the picker checks out a branch that follows it, not the local one with its name.
#[test]
fn branch_picker_when_a_branch_of_the_server_is_clicked_should_check_that_one_out() {
    // Arrange
    let mut window = open().expect("the window opens");
    let expected = at(&window, REMOTE);
    load_branches(&mut window.git.shell);
    window.run("git.select-branch-tab", &[("tab", "remotes")]);
    window.run("git.set-branch-filter", &[("text", "topic")]);
    window.git.window.run_until_parked();

    // Act
    window.click_at("git-branch-picker-row-0");
    window.settle();

    // Assert
    assert_eq!(window.repo.git(["symbolic-ref", "HEAD"]).unwrap_or_default(), "refs/heads/topic");
    assert_eq!(at(&window, "HEAD"), expected);
}

/// Covers GITBRANCH-070: a whole name names exactly that branch or tag, and a short one the branch of this repository, as in Git.
#[test]
fn commands_when_a_name_is_whole_or_short_should_take_the_branch_that_it_names() {
    for (name, whole) in [(REMOTE, REMOTE), (LOCAL, LOCAL), (NAME, LOCAL)] {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, whole);

        // Act
        window.run("git.new-branch", &[("name", "made"), ("based-on", name), ("checkout", "false")]);
        window.settle();
        window.run("git.new-tag", &[("tag", "marked"), ("commit", name)]);
        window.settle();
        window.run("git.merge-branch", &[("branch", name)]);
        confirm(&mut window, "merge");

        // Assert
        let found = [at(&window, "refs/heads/made"), at(&window, "refs/tags/marked"), at(&window, "HEAD^2")];
        assert_eq!(found, [(); 3].map(|()| expected.clone()), "{name}: {}", window.repository_message());
    }
}

/// Covers GITBRANCH-060 and GITBRANCH-061: the current branch is refused under its whole name too, and so is a whole name that nothing has.
#[test]
fn merge_and_rebase_when_a_whole_name_is_the_current_branch_or_unknown_should_be_refused() {
    let unknown = "refs/remotes/origin/nowhere";
    for (command, name) in
        [("git.merge-branch", "refs/heads/main"), ("git.rebase-onto-branch", "refs/heads/main"), ("git.merge-branch", unknown)].into_iter().chain([
            ("git.rebase-onto-branch", unknown),
            ("git.delete-branch", unknown),
            ("git.checkout-branch", unknown),
            ("git.delete-branch", "refs/heads/main"),
        ])
    {
        // Arrange
        let mut window = open().expect("the window opens");

        // Act
        let outcome = window.run(command, &[("branch", name)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {name}: {outcome:?}");
        assert_eq!(window.question().get("id").filter(|id| !id.is_null()), None::<&Value>, "{command} {name}: nothing is asked");
    }
}

/// The `ROWS` with what is checked out once the branch of the row was: the branch, and the one that it follows.
const CHECKED_OUT: [(&str, &str, &str, &str); 2] = [("remote:origin/topic", REMOTE, "refs/heads/topic", REMOTE), ("branch:origin/topic", LOCAL, LOCAL, "")];

/// Returns the branch that is checked out, its commit and the branch that it follows.
fn checked_out(window: &RepositoryWindow) -> (String, String, String) {
    let head = window.repo.git(["symbolic-ref", "HEAD"]).unwrap_or_default();
    let upstream = window.repo.git(["for-each-ref", "--format=%(upstream)", &head]).unwrap_or_default();
    (head, at(window, "HEAD"), upstream)
}

/// Returns the branches and tags here and what was last seen of the server, each as its commit, its whole name and the branch that it follows.
fn all_here(window: &RepositoryWindow) -> Vec<String> {
    let listed = window.repo.git(["for-each-ref", "--format=%(objectname) %(refname) %(upstream)"]).unwrap_or_default();
    listed.lines().map(|line| line.trim_end().to_owned()).collect()
}

/// Covers GITHISTORY-017 and GITBRANCH-073: with the setting on, a double click and Enter on a branch in the tree check out the branch of the row.
#[test]
fn branch_tree_when_a_branch_is_double_clicked_or_entered_should_check_out_the_one_of_the_row() {
    for (key, whole, current, follows) in CHECKED_OUT {
        for is_double_click in [true, false] {
            // Arrange
            let mut window = open().expect("the window opens");
            window.git.shell.context.update(|app| SettingsRegistry::set(app, &CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER, true));
            let (expected, local) = (at(&window, whole), at(&window, LOCAL));
            let rows = window.state()["treeRows"].as_array().cloned().unwrap_or_default();
            let row = rows.iter().position(|row| row["key"] == json!(key)).expect("the branch is shown");
            let selector: &'static str = format!("git-branches-row-{row}").leak();

            // Act
            if is_double_click {
                window.double_click(selector);
            } else {
                window.click_at(selector);
                window.settle();
                window.press("enter");
            }
            window.settle();

            // Assert
            let told = format!("{key}, double click: {is_double_click}: {}", window.repository_message());
            assert_eq!(checked_out(&window), (current.to_owned(), expected, follows.to_owned()), "{told}");
            assert_eq!(at(&window, LOCAL), local, "{told}: the local branch stays where it was");
        }
    }
}

/// Covers GITBRANCH-009, GITBRANCH-020, GITBRANCH-023 and GITBRANCH-073: Enter in the branch picker checks out the branch of the chosen row.
#[test]
fn branch_picker_when_enter_is_pressed_should_check_out_the_branch_of_the_row() {
    for ((key, whole, current, follows), tab) in CHECKED_OUT.into_iter().zip(["remotes", "locals"]) {
        // Arrange
        let mut window = open().expect("the window opens");
        let (expected, local) = (at(&window, whole), at(&window, LOCAL));
        load_branches(&mut window.git.shell);
        window.run("git.select-branch-tab", &[("tab", tab)]);
        window.git.window.run_until_parked();
        window.type_text("topic");

        // Act
        window.press("down");
        window.press("enter");
        window.settle();

        // Assert
        assert_eq!(checked_out(&window), (current.to_owned(), expected, follows.to_owned()), "{key}: {}", window.branches());
        assert_eq!(at(&window, LOCAL), local, "{key}: the local branch stays where it was");
    }
}

/// Covers GITBRANCH-040 and GITBRANCH-073: a new branch begins at the branch whose row was clicked in the "Based on:" list, which the dialog names as it is
/// shown.
#[test]
fn branch_dialog_when_a_row_of_the_based_on_list_is_clicked_should_begin_at_that_branch() {
    for ((key, whole), tab) in ROWS.into_iter().zip(["git-branch-base-tab-remotes", "git-branch-base-tab-locals"]) {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let expected = at(&window, whole);
        window.run("git.new-branch", &[]);
        finish_branch_reading(&mut window.git.shell);
        let main = window.git.window.update(|main_window, _| main_window.window_handle());
        let handle = window.git.shell.context.windows().into_iter().find(|handle| *handle != main).expect("the dialog opens");
        let mut dialog = VisualTestContext::from_window(handle, &window.git.shell.context);
        dialog.run_until_parked();

        // Act
        for selector in ["git-branch-base-box", tab] {
            let bounds = dialog.debug_bounds(selector).expect("the list is drawn");
            dialog.simulate_click(bounds.center(), Modifiers::none());
            dialog.run_until_parked();
            if selector != tab {
                dialog.simulate_keystrokes("tab");
                dialog.simulate_input("topic");
                dialog.run_until_parked();
            }
        }
        let row = dialog.debug_bounds("git-branch-base-row-0").expect("the branch is listed");
        dialog.simulate_click(row.center(), Modifiers::none());
        dialog.run_until_parked();
        let state = window.git.state("git.branch-dialog");
        window.run("git.set-branch-dialog-name", &[("name", "made")]);
        let is_pressed = press_create(&mut window);

        // Assert
        assert!(is_pressed, "{key}: the button is drawn");
        assert_eq!((&state["basedOn"], &state["isBaseRemote"]), (&json!(NAME), &json!(whole == REMOTE)), "{key}: {state}");
        assert_eq!(at(&window, "refs/heads/made"), expected, "{key}: {}", window.git.state("git.branch-dialog"));
    }
}

/// Covers GITBRANCH-050 and GITBRANCH-073: Rename gives the local branch that is named a new name, and a branch of the server has none to give.
#[test]
fn rename_branch_when_the_name_is_whole_or_short_should_rename_only_the_local_branch() {
    for (name, is_renamed) in [(LOCAL, true), (NAME, true), (REMOTE, false), (TAG, false)] {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", TAG, "main~2"]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let (before, server) = (all_here(&window), on_server(&window));

        // Act
        let outcome = window.run("git.rename-branch", &[("branch", name), ("name", "renamed")]);
        window.settle();

        // Assert
        let mut expected = before;
        if is_renamed {
            for line in &mut expected {
                *line = line.replace(LOCAL, "refs/heads/renamed");
            }
        }
        expected.sort();
        let mut after = all_here(&window);
        after.sort();
        assert_eq!(after, expected, "{name}: {outcome:?}");
        assert_eq!(on_server(&window), server, "{name}: {outcome:?}");
        assert_eq!(!matches!(outcome, CommandOutcome::Failed { .. }), is_renamed, "{name}: {outcome:?}");
    }
}

/// Covers GITHISTORY-013, GITBRANCH-050 and GITBRANCH-073: Rename in the menu of the local branch opens the dialog for that one, under the name that is shown.
#[test]
fn rename_branch_when_chosen_in_the_menu_should_open_the_dialog_with_the_shown_name() {
    // Arrange
    let mut window = open().expect("the window opens");
    let (tip, remote) = (at(&window, LOCAL), at(&window, REMOTE));

    // Act
    let is_drawn = choose(&mut window, "branch:origin/topic", "git.rename-branch");
    let dialog = window.git.state("git.branch-dialog");
    window.run("git.set-branch-dialog-name", &[("name", "renamed")]);
    let is_pressed = press_in_dialog(&mut window, "git-branch-rename");

    // Assert
    assert!(is_drawn && is_pressed, "the row and the button are drawn");
    assert!(!dialog.to_string().contains("refs/") && dialog.to_string().contains(NAME), "{dialog}");
    assert_eq!([at(&window, "refs/heads/renamed"), at(&window, LOCAL), at(&window, REMOTE)], [tip, String::new(), remote], "{dialog}");
}

/// Covers GITHISTORY-013 and GITBRANCH-073: Unset Upstream Branch makes the local branch that is named follow nothing, from its menu too, and every other
/// branch goes on following its own. A branch of the server follows none.
#[test]
fn unset_upstream_branch_when_the_name_is_whole_or_short_should_change_only_the_local_branch() {
    for (name, is_changed) in [(Some(LOCAL), true), (Some(NAME), true), (None, true), (Some(REMOTE), false)] {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["branch", "--quiet", "--set-upstream-to", REMOTE, NAME]).expect("git works");
        repository.git(["branch", "--quiet", "--track", "topic", REMOTE]).expect("git works");
        let mut window = open_repository(repository).expect("the window opens");
        let before = all_here(&window);

        // Act
        let told = match name {
            Some(name) => format!("{:?}", window.run("git.unset-upstream-branch", &[("branch", name)])),
            None => format!("the row is drawn: {}", choose(&mut window, "branch:origin/topic", "git.unset-upstream-branch")),
        };
        window.settle();

        // Assert
        let follows = format!("{LOCAL} {REMOTE}");
        assert!(before.iter().any(|line| line.ends_with(&follows)), "the branch follows the server's at first: {before:?}");
        let expected: Vec<String> = before.iter().map(|line| if is_changed { line.replace(&follows, LOCAL) } else { line.clone() }).collect();
        assert_eq!(all_here(&window), expected, "{name:?}: {told}");
    }
}

/// Returns `names` of local branches, each with the commit that it is at and the branch that it follows, or an empty text for one that is not there.
fn local_branches(window: &RepositoryWindow, names: [&str; 2]) -> [String; 2] {
    let listed = all_here(window);
    names.map(|name| listed.iter().find(|line| line.split(' ').nth(1) == Some(name)).cloned().unwrap_or_default())
}

/// Covers GITBRANCH-050, GITHISTORY-013 and GITBRANCH-073: a local branch that is called like the whole name of another branch is the one that is renamed, by
/// its row and by its whole name, and the branch whose whole name it has stays.
#[test]
fn rename_branch_when_a_local_branch_is_called_like_the_whole_name_of_another_should_rename_that_one() {
    let mut wrong = Vec::new();
    for other in [LOCAL, REMOTE] {
        for is_from_menu in [true, false] {
            // Arrange
            let whole = format!("refs/heads/{other}");
            let repository = repository().expect("git works");
            repository.git(["update-ref", &whole, "main~2"]).expect("git works");
            let mut window = open_repository(repository).expect("the window opens");
            let (tip, kept) = (at(&window, &whole), at(&window, other));

            // Act
            let told = if is_from_menu {
                let is_drawn = choose(&mut window, &format!("branch:{other}"), "git.rename-branch");
                let dialog = window.git.state("git.branch-dialog");
                window.run("git.set-branch-dialog-name", &[("name", "renamed")]);
                let is_pressed = press_in_dialog(&mut window, "git-branch-rename");
                format!("the row is drawn: {is_drawn}, the button is pressed: {is_pressed}, {dialog}")
            } else {
                format!("{:?}", window.run("git.rename-branch", &[("branch", &whole), ("name", "renamed")]))
            };
            window.settle();

            // Assert
            let after = [at(&window, "refs/heads/renamed"), at(&window, &whole), at(&window, other)];
            if after != [tip, String::new(), kept] {
                wrong.push(format!("{whole}, from the menu: {is_from_menu}: renamed, old and other branch are at {after:?}: {told}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers GITHISTORY-013 and GITBRANCH-073: beside a local branch that is called like the whole name of another branch, Unset Upstream Branch changes only the
/// branch that the whole name names, and nothing for a branch of the server.
#[test]
fn unset_upstream_branch_when_a_local_branch_is_called_like_the_whole_name_of_another_should_change_the_named_one() {
    for (nested, named, changed) in [
        ("refs/heads/refs/heads/origin/topic", LOCAL, Some(1)),
        ("refs/heads/refs/heads/origin/topic", "refs/heads/refs/heads/origin/topic", Some(0)),
        ("refs/heads/refs/remotes/origin/topic", REMOTE, None),
        ("refs/heads/refs/remotes/origin/topic", "refs/heads/refs/remotes/origin/topic", Some(0)),
    ] {
        // Arrange
        let repository = repository().expect("git works");
        repository.git(["update-ref", nested, "main~2"]).expect("git works");
        for section in [NAME, nested.strip_prefix("refs/heads/").unwrap_or(nested)] {
            repository.git(["config", &format!("branch.{section}.remote"), "origin"]).expect("git works");
            repository.git(["config", &format!("branch.{section}.merge"), "refs/heads/topic"]).expect("git works");
        }
        let mut window = open_repository(repository).expect("the window opens");
        let before = local_branches(&window, [nested, LOCAL]);

        // Act
        let outcome = window.run("git.unset-upstream-branch", &[("branch", named)]);
        window.settle();

        // Assert
        let suffix = format!(" {REMOTE}");
        assert!(before.iter().all(|line| line.ends_with(&suffix)), "both follow the server's at first: {before:?}");
        let mut expected = before;
        if let Some(line) = changed.and_then(|index| expected.get_mut(index)) {
            *line = line.trim_end_matches(&suffix).to_owned();
        }
        assert_eq!(local_branches(&window, [nested, LOCAL]), expected, "{named}: {outcome:?}");
    }
}
