//! Integration tests for reading the branches of a repository (specs/git/branches.md, GITBRANCH-003 to GITBRANCH-005, GITBRANCH-008, GITBRANCH-071,
//! GITBRANCH-072, GITBAR-011).

use std::collections::BTreeMap;

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_git::{
    Branch, BranchList, BranchListing, RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use serde_json::json;

use crate::{
    branches_support::{branch, branch_names, branches, finish_branch_reading, load_branches, shell_with_repository},
    git_shell::{GitShell, work_folder},
    git_window::GitWindow,
};

/// Returns a local branch of the fixture.
fn fixture_branch(name: &str, is_remote: bool, commit: &str) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: commit.to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: format!("Message of {name}"),
        follows: None,
        outgoing: None,
        incoming: None,
    }
}

/// Covers GITBRANCH-003, GITBRANCH-004, GITBRANCH-005 and GITBRANCH-071: the picker opens on Locals and the state lists all local branches and then all
/// remote ones, sorted by name without regard to case, each with its fields.
#[test]
fn show_branch_picker_when_a_repository_has_locals_and_remotes_should_list_them_sorted_with_their_fields() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    repository.git(["branch", "feature/cart-total"]).expect("git works");
    repository.git(["init", "--quiet", "--bare", "../remote.git"]).expect("git works");
    repository.git(["remote", "add", "origin", "../remote.git"]).expect("git works");
    repository.git(["push", "--quiet", "-u", "origin", "main"]).expect("git works");
    repository.git(["push", "--quiet", "origin", "feature/cart-total"]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    let state = load_branches(&mut shell);

    // Assert
    assert_eq!(state.get("isPickerOpen"), Some(&json!(true)));
    assert_eq!(state.get("pickerTab"), Some(&json!("locals")));
    assert_eq!(state.get("pickerFilter"), Some(&json!("")));
    assert_eq!(state.get("isReading"), Some(&json!(false)));
    assert_eq!(
        branch_names(&state),
        [
            ("feature/cart-total".to_owned(), false),
            ("main".to_owned(), false),
            ("origin/feature/cart-total".to_owned(), true),
            ("origin/main".to_owned(), true),
        ]
    );
    let main = branch(&state, "main").expect("main is listed");
    assert_eq!(main.get("isCurrent"), Some(&json!(true)));
    assert_eq!(main.get("isRemote"), Some(&json!(false)));
    assert_eq!(main.get("author"), Some(&json!("Ada Example <ada@example.invalid>")));
    assert_eq!(main.get("message"), Some(&json!("a.txt")));
    assert_eq!(main.get("follows"), Some(&json!("origin/main")));
    assert_eq!(main.get("outgoing"), Some(&json!(0)));
    assert_eq!(main.get("incoming"), Some(&json!(0)));
    assert_eq!(main.get("commitId").and_then(|id| id.as_str()).map(str::len), Some(40));
    assert!(main.get("date").and_then(|date| date.as_str()).is_some_and(|date| date.contains('T')), "{main:?}");
    let feature = branch(&state, "feature/cart-total").expect("feature is listed");
    assert_eq!(feature.get("isCurrent"), Some(&json!(false)));
    assert_eq!(feature.get("follows"), Some(&json!(null)));
    assert_eq!(feature.get("outgoing"), Some(&json!(null)));
    assert_eq!(feature.get("incoming"), Some(&json!(null)));
    let remote = branch(&state, "origin/main").expect("origin/main is listed");
    assert_eq!(remote.get("isCurrent"), Some(&json!(false)));
    assert_eq!(remote.get("follows"), Some(&json!(null)));
}

/// Covers GITBRANCH-003, GITBRANCH-008 and GITBRANCH-070: the tab and filter commands change the picker's state, and closing the picker is a command.
#[test]
fn branch_picker_commands_when_the_picker_is_open_should_change_its_tab_and_filter_and_close_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.select-branch-tab", &[("tab", "remotes")]);
    let remote_tab = branches(&shell).get("pickerTab").cloned();
    shell.run("git.select-branch-tab", &[("tab", "locals")]);
    let local_tab = branches(&shell).get("pickerTab").cloned();
    shell.run("git.set-branch-filter", &[("text", "CART total")]);
    let filter = branches(&shell).get("pickerFilter").cloned();
    let closed = shell.run("git.close-branch-picker", &[]);
    let after_close = branches(&shell).get("isPickerOpen").cloned();
    let bad_tab = shell.run("git.select-branch-tab", &[("tab", "tags")]);
    let closed_again = shell.run("git.close-branch-picker", &[]);

    // Assert
    assert_eq!((remote_tab, local_tab, filter), (Some(json!("remotes")), Some(json!("locals")), Some(json!("CART total"))));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(after_close, Some(json!(false)));
    assert!(matches!(bad_tab, CommandOutcome::Failed { .. }), "{bad_tab:?}");
    assert!(matches!(closed_again, CommandOutcome::Failed { .. }), "{closed_again:?}");
}

/// Covers GITBRANCH-001 and GITBAR-011: `git.show-branch-picker` toggles the picker at the status bar.
#[test]
fn show_branch_picker_when_called_twice_should_toggle_the_picker() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.show-branch-picker", &[]);
    let opened = branches(&shell).get("isPickerOpen").cloned();
    finish_branch_reading(&mut shell);
    shell.run("git.show-branch-picker", &[]);
    let closed = branches(&shell).get("isPickerOpen").cloned();

    // Assert
    assert_eq!((opened, closed), (Some(json!(true)), Some(json!(false))));
}

/// Covers GITBRANCH-071 and GITBRANCH-072: the branches are read when the picker opens, the picker opens at once, and each change of the repository reads
/// them again while they are asked for. A read that ends for an older repository is dropped.
#[test]
fn show_branch_picker_when_branches_are_read_later_should_open_at_once_and_fill_when_the_list_arrives() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ..Default::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let before = shell.reader.next_branch_read().is_some();

    // Act
    let opened = shell.run("git.show-branch-picker", &[]);
    let while_reading = branches(&shell);
    let read = shell.reader.next_branch_read().expect("the branches are being read");
    let listed = BranchListing::Ready(Box::new(BranchList {
        branches: vec![fixture_branch("main", false, "aaaa"), fixture_branch("topic", false, "bbbb")],
        unique_commits: BTreeMap::default(),
    }));
    let wanted = read.answer(listed);
    shell.context.run_until_parked();
    let filled = branches(&shell);

    // Assert
    assert!(!before, "reading the repository does not read the branches");
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(while_reading.get("isReading"), Some(&json!(true)));
    assert_eq!(while_reading.get("isPickerOpen"), Some(&json!(true)));
    assert_eq!(while_reading.get("branchCount"), Some(&json!(0)));
    assert!(wanted, "the read is still wanted");
    assert_eq!(filled.get("isReading"), Some(&json!(false)));
    assert_eq!(branch_names(&filled), [("main".to_owned(), false), ("topic".to_owned(), false)]);
}

/// Covers GITBRANCH-072 and GITBASE-015: a branch read that is still running when the solution closes is unneeded, and one that ends for another repository
/// changes nothing.
#[test]
fn branch_read_when_the_solution_closes_while_it_runs_should_be_dropped() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ..Default::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    shell.run("git.show-branch-picker", &[]);
    let read = shell.reader.next_branch_read().expect("the branches are being read");
    let is_unwanted_before = read.is_unwanted();
    shell.close_solution();
    shell.context.run_until_parked();
    let is_unwanted_after = read.is_unwanted();
    let state = branches(&shell);

    // Assert
    assert!(!is_unwanted_before);
    assert!(is_unwanted_after, "the read is no longer wanted");
    assert_eq!(state.get("isPickerOpen"), Some(&json!(false)));
    assert_eq!(state.get("branchCount"), Some(&json!(0)));
}

/// Covers GITBRANCH-072: after the repository changes, the branches are read again while the picker has asked for them, and a second read that was asked for
/// while one ran starts when it ended.
#[test]
fn repository_change_when_branches_were_asked_for_should_read_them_again() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ..Default::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.show-branch-picker", &[]);
    shell
        .reader
        .next_branch_read()
        .expect("the first read")
        .answer(BranchListing::Ready(Box::new(BranchList { branches: vec![fixture_branch("main", false, "aaaa")], unique_commits: BTreeMap::default() })));
    shell.context.run_until_parked();

    // Act
    shell.refresh();
    let read = shell.reader.next_read().expect("the repository is read again");
    let _answered = read.answer(RepositoryReading::Ready(Box::new(snapshot)));
    shell.context.run_until_parked();
    let refresh = shell.reader.next_branch_read().expect("the branches are read again after the repository changed");

    // Assert
    assert_eq!(refresh.top_folder(), work_folder());
    let _second_answer = refresh.answer(BranchListing::Unreadable { message: rustide_git::GitMessage::from_output(b"fatal: no") });
    shell.context.run_until_parked();
    let state = branches(&shell);
    assert_eq!(state.get("branchCount"), Some(&json!(1)), "an unreadable read keeps the last list");
}

/// Covers GITBRANCH-001 and GITBAR-011: a click on the branch in the status bar opens the picker above the bar, 350 by 320, and a second click closes it.
#[test]
fn branch_item_when_clicked_should_open_the_picker_above_the_status_bar() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    let shell = shell_with_repository(&repository);
    let mut window = GitWindow::new(shell).expect("the window opens");
    window.window.run_until_parked();

    // Act
    let clicked = window.click("git.branch-status-bar-item");
    finish_branch_reading(&mut window.shell);
    window.window.run_until_parked();
    let is_open = window.state("git.branches").get("isPickerOpen").cloned();
    let panel = window.bounds("git-branch-picker-panel");
    let viewport = window.window.update(|window, _| window.viewport_size());
    let second_click = window.click("git.branch-status-bar-item");
    window.window.run_until_parked();
    let is_open_after = window.state("git.branches").get("isPickerOpen").cloned();

    // Assert
    assert!(clicked, "the branch item is drawn");
    assert_eq!(is_open, Some(json!(true)));
    let bounds = panel.expect("the picker is drawn");
    assert_eq!((bounds.size.width, bounds.size.height), (px(350.0), px(320.0)));
    assert_eq!(bounds.right(), viewport.width, "it stands at the right edge of the main window: {bounds:?}");
    assert!(bounds.bottom() <= viewport.height, "it stands above the status bar: {bounds:?}");
    assert!(second_click, "the branch item is still drawn");
    assert_eq!(is_open_after, Some(json!(false)));
}
